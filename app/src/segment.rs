//! Stroke segmentation: groups ink into regions (lines of working) before recognition.
//! Clusters strokes by distance (findClusters / segmentElements), then splits clusters into
//! lines. The tuning constants are listed in docs/HOW_IT_WORKS.md.

use crate::model::{Element, ElementKind, Rect};

pub const DISTANCE_THRESHOLD: f32 = 40.0;
pub const MAX_TIME_GAP_MS: f64 = 12_000.0;
pub const LINE_Y_THRESHOLD: f32 = 70.0;
pub const HORIZONTAL_WEIGHT: f32 = 0.5;
pub const VERTICAL_WEIGHT: f32 = 1.2;
pub const TEMPORAL_WEIGHT: f32 = 0.6;
pub const TEMPORAL_NEAR_MS: f64 = 500.0;
pub const BASELINE_ALIGN_THRESHOLD: f32 = 0.4;
pub const BASELINE_BONUS: f32 = 1.3;
pub const BASELINE_DIVERGE_THRESHOLD: f32 = 1.5;
pub const BASELINE_PENALTY: f32 = 0.6;
pub const LOCAL_MARGIN_MIN_HEIGHT: f32 = 8.0;
pub const SUBSAMPLE_TARGET_COUNT: usize = 16;
pub const RECOGNITION_MIN_TOTAL_POINTS: usize = 8;
pub const RECOGNITION_MIN_BOUNDS: f32 = 15.0;
pub const RECOGNITION_MIN_TOTAL_PATH_LENGTH: f32 = 40.0;
pub const MAX_CLUSTER_ELEMENTS: usize = 10_000;
pub const SETTLE_DELAY_MS: f64 = 1200.0; // settleDelayFromPenUp
pub const SETTLE_RETRY_MS: f64 = 200.0;
pub const PEN_DOWN_WATCHDOG_MS: f64 = 15_000.0;

#[derive(Clone, Debug)]
pub struct InkItem {
    pub id: u64,
    pub pts: Vec<(f32, f32)>,
    pub bounds: Rect,
    pub created: f64,
    pub modified: f64,
    pub is_stroke: bool,
}

#[derive(Clone, Debug)]
pub struct Region {
    pub ids: Vec<u64>,
    pub bounds: Rect,
    pub baseline: f32,
    pub created: f64,
    pub modified: f64,
}

impl Region {
    /// Stable key from member ids (a group keeps its key while its strokes are unchanged).
    pub fn key(&self) -> String {
        let mut ids = self.ids.clone();
        ids.sort();
        format!("{:x}", fnv1a(&ids.iter().map(|i| format!("{i:x}")).collect::<Vec<_>>().join(",")))
    }
}

/// FNV-1a 32-bit (hashString).
pub fn fnv1a(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for c in s.encode_utf16() {
        h ^= c as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

pub fn adaptive_threshold(height: f32, base: f32) -> f32 {
    (base.max(0.9 * height)).min(600.0)
}

fn quantile(mut v: Vec<f32>, q: f32) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let idx = ((v.len() - 1) as f32 * q).round() as usize;
    Some(v[idx.min(v.len() - 1)])
}

/// Arc-length resampling to `target` points (subsample in findClusters).
pub fn subsample(pts: &[(f32, f32)], target: usize) -> Vec<(f32, f32)> {
    if pts.len() <= target {
        return pts.to_vec();
    }
    let total: f32 = pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum();
    if total == 0.0 {
        return vec![pts[0]];
    }
    let step = total / (target as f32 - 1.0);
    let mut out = vec![pts[0]];
    let mut carry = 0.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let s = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        if s == 0.0 {
            continue;
        }
        let mut need = step - carry;
        while need <= s {
            let f = need / s;
            out.push((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f));
            need += step;
        }
        carry = s - (need - step);
    }
    let last = *pts.last().unwrap();
    let tail = *out.last().unwrap();
    if ((last.0 - tail.0).powi(2) + (last.1 - tail.1).powi(2)).sqrt() > 0.1 * step {
        out.push(last);
    }
    out
}

/// Deterministic PRNG seeded from the point sequence (via an FNV hash).
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(1831565813);
        let mut e = self.0;
        e = (e ^ (e >> 15)).wrapping_mul(1 | e);
        e ^= e.wrapping_add((e ^ (e >> 7)).wrapping_mul(61 | e));
        ((e ^ (e >> 14)) as f64 / 4294967296.0) as f32
    }
}

/// Baseline of one stroke: RANSAC line fit (50 tries, tolerance max(4, 0.15*lineY)),
/// evaluated at the median inlier x; falls back to the 80th percentile of y.
pub fn baseline(pts: &[(f32, f32)]) -> Option<f32> {
    if pts.len() < 3 {
        return None;
    }
    let step = (pts.len() + 399) / 400;
    let r: Vec<(f32, f32)> = pts.iter().step_by(step.max(1)).cloned().collect();
    let key = format!("n{}:{:.0},{:.0}", r.len(), r[0].0 * 1000.0, r[0].1 * 1000.0);
    let mut rng = Rng(fnv1a(&key).max(1));
    let tol = 4.0f32.max(LINE_Y_THRESHOLD * 0.15);
    let mut best: Option<(f32, f32, Vec<(f32, f32)>, f32)> = None;
    for _ in 0..50 {
        let a = r[((rng.next() * r.len() as f32) as usize).min(r.len() - 1)];
        let b = r[((rng.next() * r.len() as f32) as usize).min(r.len() - 1)];
        if a == b {
            continue;
        }
        let dx = b.0 - a.0;
        if dx.abs() < 0.001 {
            continue;
        }
        let slope = (b.1 - a.1) / dx;
        let icpt = a.1 - slope * a.0;
        let mut inl = vec![];
        let mut err = 0.0;
        for p in &r {
            let e = (p.1 - (slope * p.0 + icpt)).abs();
            if e <= tol {
                inl.push(*p);
                err += e;
            }
        }
        let better = match &best {
            None => !inl.is_empty(),
            Some((_, _, bi, be)) => inl.len() > bi.len() || (inl.len() == bi.len() && err < *be),
        };
        if better {
            best = Some((slope, icpt, inl, err));
        }
    }
    if let Some((s, i, inl, _)) = best {
        if let Some(mx) = quantile(inl.iter().map(|p| p.0).collect(), 0.5) {
            return Some(s * mx + i);
        }
    }
    quantile(r.iter().map(|p| p.1).collect(), 0.8)
}

pub fn ink_items(elements: &[Element]) -> Vec<InkItem> {
    elements
        .iter()
        .filter(|e| e.is_ink())
        .map(|e| {
            let pts = match &e.kind {
                ElementKind::Stroke { pts, .. } => pts.iter().map(|p| (p.x, p.y)).collect(),
                ElementKind::Shape { a, b, .. } => vec![*a, *b],
                _ => vec![],
            };
            InkItem { id: e.id, pts, bounds: e.bounds(), created: e.created, modified: e.modified, is_stroke: matches!(e.kind, ElementKind::Stroke { .. }) }
        })
        .collect()
}

/// findClusters + union-find. Returns groups of indices.
pub fn find_clusters(items: &[InkItem]) -> Vec<Vec<usize>> {
    let n = items.len();
    if n == 0 {
        return vec![];
    }
    if n == 1 {
        return vec![vec![0]];
    }
    if n > MAX_CLUSTER_ELEMENTS {
        return vec![];
    }
    let med_h = quantile(items.iter().map(|e| e.bounds.h).collect(), 0.5).unwrap_or(0.0);
    let global_margin = adaptive_threshold(med_h, DISTANCE_THRESHOLD);
    let subs: Vec<Vec<(f32, f32)>> = items.iter().map(|e| subsample(&e.pts, SUBSAMPLE_TARGET_COUNT)).collect();
    let bases: Vec<Option<f32>> = items.iter().map(|e| if e.is_stroke && e.pts.len() >= 3 { baseline(&e.pts) } else { None }).collect();
    let should_merge = |i: usize, j: usize| -> bool {
        let (a, b) = (&items[i], &items[j]);
        let h = a.bounds.h.max(b.bounds.h);
        let local = if h < LOCAL_MARGIN_MIN_HEIGHT { med_h } else { h };
        let thr = adaptive_threshold(local, DISTANCE_THRESHOLD);
        // weighted closest-point distance between the subsampled strokes
        let mut best = f32::MAX;
        for p in &subs[i] {
            for q in &subs[j] {
                let dx = (p.0 - q.0) * HORIZONTAL_WEIGHT;
                let dy = (p.1 - q.1) * VERTICAL_WEIGHT;
                best = best.min(dx * dx + dy * dy);
            }
        }
        let dist = best.sqrt();
        // temporal factor: 1 within 500 ms, fading linearly to 0.6 at 12 s
        let gap = if a.created <= 0.0 || b.created <= 0.0 {
            None
        } else {
            Some((a.modified - b.created).abs().min((b.modified - a.created).abs()))
        };
        let tf = match gap {
            None => 1.0,
            Some(g) if g <= TEMPORAL_NEAR_MS => 1.0,
            Some(g) if g >= MAX_TIME_GAP_MS => TEMPORAL_WEIGHT,
            Some(g) => 1.0 - (1.0 - TEMPORAL_WEIGHT) * ((g - TEMPORAL_NEAR_MS) / (MAX_TIME_GAP_MS - TEMPORAL_NEAR_MS)) as f32,
        };
        let w = thr * tf;
        let bf = match (bases[i], bases[j]) {
            (Some(x), Some(y)) if w > 0.0 => {
                let r = (x - y).abs() / w;
                if r < BASELINE_ALIGN_THRESHOLD {
                    BASELINE_BONUS
                } else if r > BASELINE_DIVERGE_THRESHOLD {
                    BASELINE_PENALTY
                } else {
                    1.0
                }
            }
            _ => 1.0,
        };
        dist < w * bf
    };
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut Vec<usize>, mut e: usize) -> usize {
        while e != p[e] {
            p[e] = p[p[e]];
            e = p[e];
        }
        e
    }
    for i in 0..n {
        for j in (i + 1)..n {
            let bi = items[i].bounds.expand(global_margin);
            if !bi.intersects(&items[j].bounds.expand(0.0).expand(0.0)) && !bi.intersects(&items[j].bounds.expand(global_margin)) {
                continue;
            }
            if find(&mut parent, i) != find(&mut parent, j) && should_merge(i, j) {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                parent[ri] = rj;
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..n {
        let r = find(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    groups.into_values().collect()
}

/// Split a cluster into lines by baseline (segmentElements' line-splitting pass for text/math).
fn split_lines(items: &[InkItem], members: &[usize]) -> Vec<Vec<usize>> {
    if members.len() <= 1 {
        return vec![members.to_vec()];
    }
    // Vertical interval projection. Strokes whose vertical extents overlap, directly
    // or through a chain, form one line; superscripts stay with their base.
    let mut ms: Vec<usize> = members.to_vec();
    ms.sort_by(|a, b| items[*a].bounds.y.partial_cmp(&items[*b].bounds.y).unwrap());
    let mut lines: Vec<(Vec<usize>, f32)> = vec![];
    for i in ms {
        let b = &items[i].bounds;
        let (y0, y1) = (b.y + b.h * 0.12, b.bottom() - b.h * 0.12);
        match lines.last_mut() {
            Some(l) if y0 <= l.1 => {
                l.0.push(i);
                l.1 = l.1.max(y1);
            }
            _ => lines.push((vec![i], y1)),
        }
    }
    lines.into_iter().map(|l| l.0).collect()
}

/// Full segmentation: cluster, then split each cluster into lines; drop regions too small
/// to recognise (min 8 points, 15 px bounds, 40 px of path).
pub fn segment(elements: &[Element]) -> Vec<Region> {
    let items = ink_items(elements);
    let mut out = vec![];
    for cl in find_clusters(&items) {
        for line in split_lines(&items, &cl) {
            let mut b = items[line[0]].bounds.clone();
            let mut pts = 0usize;
            let mut path = 0.0f32;
            let (mut c, mut m) = (f64::MAX, 0.0f64);
            for &i in &line {
                b = b.union(&items[i].bounds);
                pts += items[i].pts.len();
                path += items[i].pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum::<f32>();
                c = c.min(items[i].created);
                m = m.max(items[i].modified);
            }
            if pts < RECOGNITION_MIN_TOTAL_POINTS || (b.w.max(b.h)) < RECOGNITION_MIN_BOUNDS || path < RECOGNITION_MIN_TOTAL_PATH_LENGTH {
                continue;
            }
            let all: Vec<(f32, f32)> = line.iter().flat_map(|&i| items[i].pts.clone()).collect();
            let baseline = quantile(all.iter().map(|p| p.1).collect(), 0.8).unwrap_or(b.bottom());
            out.push(Region { ids: line.iter().map(|&i| items[i].id).collect(), bounds: b, baseline, created: c, modified: m });
        }
    }
    out.sort_by(|a, b| a.bounds.y.partial_cmp(&b.bounds.y).unwrap().then(a.bounds.x.partial_cmp(&b.bounds.x).unwrap()));
    out
}
