//! Offline handwriting reader for maths. OpenDerive reads ink locally with a template matcher
//! ($P point-cloud recogniser, Vatavu/Anthony/Wobbrock 2012) that the user can teach, then
//! assembles symbols into an expression using their size and position (superscripts).
//! An optional Claude key replaces this reader with a cloud model (see ai.rs).

use serde::{Deserialize, Serialize};

pub const N_POINTS: usize = 32;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Template {
    pub label: String,
    pub strokes: Vec<Vec<(f32, f32)>>,
    #[serde(default)]
    pub user: bool,
}

#[derive(Clone, Copy, Debug)]
struct CP {
    x: f32,
    y: f32,
}

fn resample(strokes: &[Vec<(f32, f32)>], n: usize) -> Vec<CP> {
    let total: f32 = strokes
        .iter()
        .map(|s| s.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum::<f32>())
        .sum();
    let mut out = vec![];
    if total <= 0.0 {
        let p = strokes.iter().flatten().next().cloned().unwrap_or((0.0, 0.0));
        return vec![CP { x: p.0, y: p.1 }; n];
    }
    let iv = total / (n as f32 - 1.0);
    let mut acc = 0.0;
    for s in strokes {
        if s.is_empty() {
            continue;
        }
        let mut pts = s.clone();
        if out.is_empty() {
            out.push(CP { x: pts[0].0, y: pts[0].1 });
        }
        let mut i = 1;
        while i < pts.len() {
            let (a, b) = (pts[i - 1], pts[i]);
            let d = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            if acc + d >= iv && d > 0.0 {
                let f = (iv - acc) / d;
                let q = (a.0 + f * (b.0 - a.0), a.1 + f * (b.1 - a.1));
                out.push(CP { x: q.0, y: q.1 });
                pts.insert(i, q);
                acc = 0.0;
            } else {
                acc += d;
            }
            i += 1;
        }
    }
    while out.len() < n {
        let l = *out.last().unwrap();
        out.push(l);
    }
    out.truncate(n);
    out
}

pub const THIN_RATIO: f32 = 0.3;

fn is_thin(p: &[CP]) -> bool {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for q in p {
        x0 = x0.min(q.x);
        y0 = y0.min(q.y);
        x1 = x1.max(q.x);
        y1 = y1.max(q.y);
    }
    let (w, h) = ((x1 - x0).max(1e-3), (y1 - y0).max(1e-3));
    w.min(h) / w.max(h) < THIN_RATIO
}

/// stretch=true scales each axis to the unit box (shape regardless of width); false keeps the
/// proportions (uniform scale, as in $P). Thin symbols (1, (, ), /) are compared uniformly
/// so curvature and slant survive; everything else stretched, so narrow handwriting matches.
fn normalize(mut p: Vec<CP>, stretch: bool) -> Vec<CP> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for q in &p {
        x0 = x0.min(q.x);
        y0 = y0.min(q.y);
        x1 = x1.max(q.x);
        y1 = y1.max(q.y);
    }
    let (w, h) = ((x1 - x0).max(1e-3), (y1 - y0).max(1e-3));
    let (sx, sy) = if !stretch || w.min(h) / w.max(h) < 0.08 { (w.max(h), w.max(h)) } else { (w, h) };
    for q in p.iter_mut() {
        q.x = (q.x - x0) / sx;
        q.y = (q.y - y0) / sy;
    }
    let cx = p.iter().map(|q| q.x).sum::<f32>() / p.len() as f32;
    let cy = p.iter().map(|q| q.y).sum::<f32>() / p.len() as f32;
    for q in p.iter_mut() {
        q.x -= cx;
        q.y -= cy;
    }
    p
}

fn cloud_distance(a: &[CP], b: &[CP], start: usize) -> f32 {
    let n = a.len();
    let mut matched = vec![false; n];
    let mut sum = 0.0;
    let mut i = start;
    loop {
        let mut best = f32::MAX;
        let mut idx = 0;
        for j in 0..n {
            if !matched[j] {
                let d = (a[i].x - b[j].x).powi(2) + (a[i].y - b[j].y).powi(2);
                if d < best {
                    best = d;
                    idx = j;
                }
            }
        }
        matched[idx] = true;
        let weight = 1.0 - ((i + n - start) % n) as f32 / n as f32;
        sum += weight * best.sqrt();
        i = (i + 1) % n;
        if i == start {
            break;
        }
    }
    sum
}

fn greedy(a: &[CP], b: &[CP]) -> f32 {
    let n = a.len();
    let step = ((n as f32).powf(0.5)).floor() as usize;
    let mut m = f32::MAX;
    let mut i = 0;
    while i < n {
        m = m.min(cloud_distance(a, b, i)).min(cloud_distance(b, a, i));
        i += step.max(1);
    }
    m
}

pub struct Prepared {
    pub label: String,
    cloud: Vec<CP>,
    cloud_u: Vec<CP>,
    aspect: f32,
    nstrokes: usize,
}

pub fn prepare(t: &Template) -> Prepared {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in t.strokes.iter().flatten() {
        x0 = x0.min(p.0);
        y0 = y0.min(p.1);
        x1 = x1.max(p.0);
        y1 = y1.max(p.1);
    }
    Prepared { label: t.label.clone(), cloud: normalize(resample(&t.strokes, N_POINTS), true), cloud_u: normalize(resample(&t.strokes, N_POINTS), false), aspect: (x1 - x0 + 0.05) / (y1 - y0 + 0.05), nstrokes: t.strokes.len() }
}

/// Built-in glyphs (unit box, y down). Several variants for common letterforms.
pub fn builtin_templates() -> Vec<Template> {
    fn t(label: &str, strokes: &[&[(f32, f32)]]) -> Template {
        Template { label: label.into(), strokes: strokes.iter().map(|s| s.to_vec()).collect(), user: false }
    }
    let circle = |cx: f32, cy: f32, rx: f32, ry: f32, start: f32, sweep: f32, n: usize| -> Vec<(f32, f32)> {
        (0..=n).map(|i| {
            let a = start + sweep * i as f32 / n as f32;
            (cx + rx * a.cos(), cy + ry * a.sin())
        }).collect()
    };
    let zero = circle(0.5, 0.5, 0.32, 0.5, -1.57, 6.28, 24);
    let zero_b = circle(0.5, 0.5, 0.32, 0.5, -1.57, -6.28, 24);
    let mut six = vec![(0.72, 0.02), (0.45, 0.1), (0.25, 0.4)];
    six.extend(circle(0.5, 0.74, 0.28, 0.26, 3.14, 6.28, 16));
    let mut nine = circle(0.5, 0.28, 0.28, 0.26, 0.0, -6.28, 16);
    nine.extend([(0.78, 0.3), (0.72, 1.0)]);
    let mut a_glyph = circle(0.5, 0.55, 0.32, 0.42, -0.3, -5.6, 16);
    a_glyph.extend([(0.82, 0.15), (0.82, 1.0)]);
    let c_glyph = circle(0.55, 0.5, 0.38, 0.48, -0.7, -4.9, 16);
    vec![
        t("0", &[&zero]),
        t("0", &[&zero_b]),
        t("1", &[&[(0.5, 0.0), (0.5, 1.0)]]),
        t("1", &[&[(0.25, 0.25), (0.55, 0.0), (0.55, 1.0)]]),
        t("2", &[&[(0.12, 0.25), (0.3, 0.04), (0.6, 0.0), (0.85, 0.2), (0.8, 0.45), (0.12, 1.0), (0.9, 1.0)]]),
        t("2", &[&[(0.15, 0.2), (0.45, 0.0), (0.8, 0.12), (0.78, 0.4), (0.4, 0.75), (0.1, 1.0), (0.9, 0.98)]]),
        t("3", &[&[(0.15, 0.1), (0.5, 0.0), (0.8, 0.15), (0.75, 0.4), (0.45, 0.5), (0.8, 0.6), (0.85, 0.85), (0.5, 1.0), (0.15, 0.9)]]),
        t("4", &[&[(0.65, 1.0), (0.65, 0.0), (0.08, 0.68), (0.92, 0.68)]]),
        t("4", &[&[(0.5, 0.0), (0.1, 0.65), (0.9, 0.65)], &[(0.68, 0.25), (0.68, 1.0)]]),
        t("5", &[&[(0.8, 0.0), (0.25, 0.0), (0.2, 0.45), (0.55, 0.38), (0.82, 0.6), (0.75, 0.9), (0.45, 1.0), (0.12, 0.9)]]),
        t("5", &[&[(0.25, 0.0), (0.2, 0.45), (0.55, 0.38), (0.82, 0.6), (0.75, 0.9), (0.45, 1.0), (0.12, 0.9)], &[(0.25, 0.0), (0.85, 0.0)]]),
        t("6", &[&six]),
        t("7", &[&[(0.1, 0.0), (0.9, 0.0), (0.4, 1.0)]]),
        t("7", &[&[(0.1, 0.0), (0.9, 0.0), (0.4, 1.0)], &[(0.3, 0.5), (0.8, 0.5)]]),
        t("8", &[&[(0.5, 0.5), (0.2, 0.3), (0.3, 0.04), (0.7, 0.04), (0.8, 0.3), (0.5, 0.5), (0.15, 0.75), (0.3, 0.98), (0.7, 0.98), (0.85, 0.75), (0.5, 0.5)]]),
        t("9", &[&nine]),
        t("x", &[&[(0.1, 0.1), (0.9, 0.9)], &[(0.9, 0.1), (0.1, 0.9)]]),
        t("x", &[&[(0.05, 0.15), (0.3, 0.0), (0.5, 0.5), (0.65, 0.95), (0.95, 0.85)], &[(0.85, 0.1), (0.15, 0.9)]]),
        t("y", &[&[(0.1, 0.0), (0.5, 0.5)], &[(0.9, 0.0), (0.25, 1.0)]]),
        t("y", &[&[(0.1, 0.0), (0.25, 0.42), (0.6, 0.45), (0.85, 0.0), (0.78, 0.9), (0.45, 1.0), (0.2, 0.85)]]),
        t("+", &[&[(0.5, 0.0), (0.5, 1.0)], &[(0.0, 0.5), (1.0, 0.5)]]),
        t("+", &[&[(0.0, 0.5), (1.0, 0.5)], &[(0.5, 0.0), (0.5, 1.0)]]),
        t("(", &[&[(0.6, 0.0), (0.46, 0.3), (0.44, 0.7), (0.6, 1.0)]]),
        t(")", &[&[(0.4, 0.0), (0.54, 0.3), (0.56, 0.7), (0.4, 1.0)]]),
        t("/", &[&[(0.8, 0.0), (0.2, 1.0)]]),
        t("a", &[&a_glyph]),
        t("c", &[&c_glyph]),
        t("n", &[&[(0.1, 0.1), (0.1, 1.0), (0.2, 0.3), (0.55, 0.05), (0.85, 0.3), (0.85, 1.0)]]),
        t("t", &[&[(0.5, 0.0), (0.5, 0.88), (0.75, 1.0)], &[(0.12, 0.3), (0.88, 0.3)]]),
        t("z", &[&[(0.1, 0.0), (0.9, 0.0), (0.1, 1.0), (0.9, 1.0)]]),
        t("r", &[&[(0.15, 0.1), (0.15, 1.0), (0.2, 0.4), (0.5, 0.05), (0.85, 0.1)]]),
    ]
}

/// One recognised symbol with its box.
#[derive(Clone, Debug)]
pub struct Sym {
    pub label: String,
    pub score: f32,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub strokes: Vec<usize>,
}

pub struct Reader {
    prepared: Vec<Prepared>,
}

impl Reader {
    pub fn new(user: &[Template]) -> Self {
        let mut all = builtin_templates();
        all.extend(user.iter().cloned());
        Reader { prepared: all.iter().map(prepare).collect() }
    }

    pub fn classify(&self, strokes: &[Vec<(f32, f32)>]) -> (String, f32) {
        let raw = resample(strokes, N_POINTS);
        let thin = is_thin(&raw);
        let cloud = normalize(raw, !thin);
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in strokes.iter().flatten() {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        let aspect = (x1 - x0 + 0.05 * (y1 - y0).max(1.0)) / (y1 - y0 + 0.05 * (y1 - y0).max(1.0));
        let mut best = (String::from("?"), f32::MAX);
        for t in &self.prepared {
            let mut d = greedy(&cloud, if thin { &t.cloud_u } else { &t.cloud });
            // gentle penalties for stroke-count and aspect mismatch
            if t.nstrokes != strokes.len() {
                d *= 1.15;
            }
            let ar = (aspect / t.aspect).ln().abs();
            d *= 1.0 + 0.25 * ar.min(2.0);
            if d < best.1 {
                best = (t.label.clone(), d);
            }
        }
        let score = (1.0 - best.1 / 12.0).clamp(0.0, 1.0);
        (best.0, score)
    }

    /// Read one line of strokes into text such as "4x+6=26" or "x^2".
    pub fn read_line(&self, strokes: &[Vec<(f32, f32)>]) -> (String, Vec<Sym>, f32) {
        if strokes.is_empty() {
            return (String::new(), vec![], 0.0);
        }
        let boxes: Vec<(f32, f32, f32, f32)> = strokes
            .iter()
            .map(|s| {
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for p in s {
                    x0 = x0.min(p.0);
                    y0 = y0.min(p.1);
                    x1 = x1.max(p.0);
                    y1 = y1.max(p.1);
                }
                (x0, y0, x1, y1)
            })
            .collect();
        let line_h = {
            let mut hs: Vec<f32> = boxes.iter().map(|b| b.3 - b.1).collect();
            hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            hs[hs.len() * 3 / 4].max(8.0)
        };
        // group strokes into symbols by horizontal overlap
        let mut order: Vec<usize> = (0..strokes.len()).collect();
        order.sort_by(|a, b| boxes[*a].0.partial_cmp(&boxes[*b].0).unwrap());
        let mut groups: Vec<(Vec<usize>, (f32, f32, f32, f32))> = vec![];
        for i in order {
            let b = boxes[i];
            let mut joined = false;
            if let Some(g) = groups.last_mut() {
                let gb = g.1;
                let ov = (b.2.min(gb.2) - b.0.max(gb.0)).max(0.0);
                let narrow = (b.2 - b.0).min(gb.2 - gb.0).max(1.0);
                let flat_b = (b.3 - b.1) < 0.3 * line_h;
                let flat_g = (gb.3 - gb.1) < 0.3 * line_h;
                // "=" : two flat strokes stacked; general: strong horizontal overlap
                let cx = (b.0 + b.2) * 0.5;
                let centre_inside = cx > gb.0 + 0.15 * (gb.2 - gb.0) && cx < gb.2 - 0.15 * (gb.2 - gb.0);
                if ov / narrow > 0.45 || (flat_b && flat_g && ov / narrow > 0.3) || centre_inside {
                    g.0.push(i);
                    g.1 = (gb.0.min(b.0), gb.1.min(b.1), gb.2.max(b.2), gb.3.max(b.3));
                    joined = true;
                }
            }
            if !joined {
                groups.push((vec![i], b));
            }
        }
        let mut syms = vec![];
        let mut conf = 0.0;
        for (ids, b) in &groups {
            let w = b.2 - b.0;
            let h = b.3 - b.1;
            let (label, score) = if ids.len() == 1 && w.max(h) < 0.18 * line_h {
                (".".to_string(), 0.9)
            } else if ids.len() == 1 && h < 0.3 * line_h && w > 1.6 * h {
                ("-".to_string(), 0.95)
            } else if ids.len() == 2 && ids.iter().all(|&i| (boxes[i].3 - boxes[i].1) < 0.3 * line_h && (boxes[i].2 - boxes[i].0) > 1.6 * (boxes[i].3 - boxes[i].1)) {
                ("=".to_string(), 0.95)
            } else {
                let s: Vec<Vec<(f32, f32)>> = ids.iter().map(|&i| strokes[i].clone()).collect();
                self.classify(&s)
            };
            conf += score;
            syms.push(Sym { label, score, x0: b.0, y0: b.1, x1: b.2, y1: b.3, strokes: ids.clone() });
        }
        conf /= syms.len().max(1) as f32;
        (assemble(&syms, line_h), syms, conf)
    }
}

/// Build text from symbols: raised, smaller symbols after a base become ^exponents.
pub fn assemble(syms: &[Sym], line_h: f32) -> String {
    let mut out = String::new();
    let mut in_sup = false;
    let mut base: Option<&Sym> = None;
    let mut sup_buf = String::new();
    let flush = |out: &mut String, buf: &mut String| {
        if !buf.is_empty() {
            if buf.chars().count() == 1 {
                out.push('^');
                out.push_str(buf);
            } else {
                out.push_str("^(");
                out.push_str(buf);
                out.push(')');
            }
            buf.clear();
        }
    };
    for s in syms {
        let h = s.y1 - s.y0;
        let is_sup = if let Some(b) = base {
            let bh = (b.y1 - b.y0).max(1.0);
            let mid = b.y0 + bh * 0.5;
            s.y1 < mid + 0.1 * bh && s.y0 < b.y0 - 0.25 * bh && h < 1.3 * bh.max(line_h * 0.6) && !matches!(s.label.as_str(), "-" | "=" | ".") && s.x0 > b.x0
        } else {
            false
        };
        if is_sup {
            in_sup = true;
            sup_buf.push_str(&s.label);
            continue;
        }
        if in_sup {
            flush(&mut out, &mut sup_buf);
            in_sup = false;
        }
        out.push_str(&s.label);
        if !matches!(s.label.as_str(), "+" | "-" | "=" | "(" | "/" | ".") {
            base = Some(s);
        } else {
            base = None;
        }
    }
    flush(&mut out, &mut sup_buf);
    out
}

/// Synthetic handwriting: lays out glyph templates with a little jitter. Used for the demo page,
/// practice-exam working space hints and tests.
pub fn write_text(text: &str, x: f32, y: f32, size: f32, seed: u32) -> Vec<Vec<(f32, f32)>> {
    let tm = builtin_templates();
    let mut s = seed.max(1);
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        (s % 1000) as f32 / 1000.0 - 0.5
    };
    let mut out = vec![];
    let mut cx = x;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let (sup, ch) = if c == '^' && i + 1 < chars.len() {
            i += 1;
            (true, chars[i])
        } else {
            (false, c)
        };
        let (sz, oy) = if sup { (size * 0.55, -size * 0.25) } else { (size, 0.0) };
        let w = match ch {
            '1' | '(' | ')' | '.' => sz * 0.35,
            '-' => sz * 0.55,
            ' ' => sz * 0.4,
            _ => sz * 0.62,
        };
        let stroke_pts = |pts: &[(f32, f32)], ox: f32, oy: f32, sx: f32, sy: f32, j: &mut dyn FnMut() -> f32| -> Vec<(f32, f32)> {
            let mut v = vec![];
            for k in 0..pts.len() {
                let a = pts[k];
                if k + 1 < pts.len() {
                    let b = pts[k + 1];
                    for t in 0..6 {
                        let f = t as f32 / 6.0;
                        v.push((ox + (a.0 + (b.0 - a.0) * f) * sx + j() * 0.6, oy + (a.1 + (b.1 - a.1) * f) * sy + j() * 0.6));
                    }
                } else {
                    v.push((ox + a.0 * sx, oy + a.1 * sy));
                }
            }
            v
        };
        match ch {
            ' ' => {}
            '-' => out.push(stroke_pts(&[(0.0, 0.0), (1.0, 0.02)], cx, y + oy + sz * 0.5, w, sz, &mut rnd)),
            '=' => {
                out.push(stroke_pts(&[(0.0, 0.0), (1.0, 0.0)], cx, y + oy + sz * 0.35, w, sz, &mut rnd));
                out.push(stroke_pts(&[(0.0, 0.0), (1.0, 0.0)], cx, y + oy + sz * 0.65, w, sz, &mut rnd));
            }
            _ => {
                if let Some(t) = tm.iter().find(|t| t.label == ch.to_string()) {
                    let small = matches!(ch, 'x' | 'y' | 'a' | 'c' | 'n' | 'z' | 'r' | '+');
                    let (ty, th) = if small { (sz * 0.3, sz * 0.7) } else { (0.0, sz) };
                    for st in &t.strokes {
                        out.push(stroke_pts(st, cx - if matches!(ch, '(' | ')') { 0.4 * th * 1.2 } else { 0.0 } + rnd() * 1.5, y + oy + ty + rnd() * 1.5, if matches!(ch, '(' | ')') { th * 1.2 } else { w * 0.9 }, th, &mut rnd));
                    }
                }
            }
        }
        cx += w + sz * 0.12;
        i += 1;
    }
    out
}
