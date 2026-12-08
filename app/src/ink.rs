//! Pen engine: input stabilisation, pressure-sensitive stroke outlines and shape snapping.

use crate::model::{PenStyle, Pt, ShapeKind};

pub const RECOMMENDED_STABILIZATION: f32 = 35.0;
pub const INK_SHAPE_DWELL_MS: f64 = 750.0;
pub const INK_SHAPE_DWELL_TOLERANCE: f32 = 6.0;

/// stabilizePoint: exponential follow of the raw pointer.
/// k = level/100 * 6 / zoom; position follows by 1-e^(-d/k), pressure by 1-e^(-d/(0.7k)).
pub fn stabilize(raw: Pt, prev: Option<Pt>, level: f32, zoom: f32) -> Pt {
    let Some(r) = prev else { return raw };
    if level <= 0.0 {
        return raw;
    }
    let k = level / 100.0 * 6.0 / zoom.max(0.05);
    if k <= 0.0 {
        return raw;
    }
    let d = ((raw.x - r.x).powi(2) + (raw.y - r.y).powi(2)).sqrt();
    if d <= 0.0 {
        return Pt { x: r.x, y: r.y, p: r.p, t: raw.t };
    }
    let u = 1.0 - (-d / k).exp();
    let c = 1.0 - (-d / (0.7 * k)).exp();
    Pt { x: r.x + u * (raw.x - r.x), y: r.y + u * (raw.y - r.y), p: r.p + c * (raw.p - r.p), t: raw.t }
}

#[derive(Clone, Copy, Debug)]
pub struct InkOptions {
    pub size: f32,
    pub thinning: f32,
    pub smoothing: f32,
    pub streamline: f32,
    pub simulate_pressure: bool,
    pub taper_start: f32,
    pub taper_end: f32,
    pub taper_cubic: bool,
}

/// getInkOptions: per-pen presets (pen / pencil / fountain pen).
pub fn ink_options(style: PenStyle, width: f32, real_pressure: bool) -> InkOptions {
    let simulate = !real_pressure;
    let base = InkOptions {
        size: width,
        thinning: 0.0,
        smoothing: 0.5,
        streamline: 0.5,
        simulate_pressure: simulate,
        taper_start: 0.0,
        taper_end: 0.0,
        taper_cubic: false,
    };
    match style {
        PenStyle::Pencil => InkOptions { thinning: 0.1, smoothing: 0.9, streamline: 0.4, simulate_pressure: false, ..base },
        PenStyle::Fountain => {
            if real_pressure {
                // stylus preset: thinning .7 smoothing .6 streamline .55 taper 5 linear
                InkOptions { thinning: 0.7, smoothing: 0.6, streamline: 0.55, simulate_pressure: false, taper_start: 5.0, taper_end: 5.0, taper_cubic: false, ..base }
            } else {
                // mouse preset: thinning .65 smoothing .75 streamline .65 simulated, taper 20 cubic
                InkOptions { thinning: 0.65, smoothing: 0.75, streamline: 0.65, simulate_pressure: true, taper_start: 20.0, taper_end: 20.0, taper_cubic: true, ..base }
            }
        }
        PenStyle::Highlighter => InkOptions { size: width, streamline: 0.5, simulate_pressure: false, ..base },
        PenStyle::Pen => InkOptions { streamline: 0.0, ..base },
    }
}

pub fn has_real_pressure(pts: &[Pt]) -> bool {
    pts.iter().any(|p| (p.p - 0.5).abs() > 0.01 && p.p > 0.0)
}

/// Left/right edge pairs of the outline, plus per-point radius, in the style of the
/// "perfect-freehand" family of algorithms (getStroke).
pub fn outline(pts: &[Pt], o: &InkOptions) -> Vec<(f32, f32, f32, f32)> {
    if pts.is_empty() {
        return vec![];
    }
    // 1. streamline: each point eases toward the input by t = 0.15 + (1-streamline)*0.85
    let t = 0.15 + (1.0 - o.streamline) * 0.85;
    let mut sp: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(pts.len()); // x,y,pressure,running length
    let mut prev = (pts[0].x, pts[0].y);
    let mut run = 0.0;
    sp.push((prev.0, prev.1, pts[0].p, 0.0));
    for p in pts.iter().skip(1) {
        let nx = prev.0 + (p.x - prev.0) * t;
        let ny = prev.1 + (p.y - prev.1) * t;
        let d = ((nx - prev.0).powi(2) + (ny - prev.1).powi(2)).sqrt();
        if d < 0.05 {
            continue;
        }
        run += d;
        sp.push((nx, ny, p.p, run));
        prev = (nx, ny);
    }
    if let Some(last) = pts.last() {
        let d = ((last.x - prev.0).powi(2) + (last.y - prev.1).powi(2)).sqrt();
        if d > 0.05 {
            run += d;
            sp.push((last.x, last.y, last.p, run));
        }
    }
    let total = run.max(0.0001);
    // 2. pressure (simulated from speed when no stylus): rate of change 0.275
    let mut out = Vec::with_capacity(sp.len());
    let mut prev_pressure = if o.simulate_pressure { 0.5 } else { sp[0].2 };
    let n = sp.len();
    let min_dist = (o.size * o.smoothing).powi(2) * 0.02;
    let mut last_kept: Option<(f32, f32)> = None;
    for i in 0..n {
        let (x, y, p_in, len) = sp[i];
        let (dx, dy) = if i + 1 < n {
            (sp[i + 1].0 - x, sp[i + 1].1 - y)
        } else if i > 0 {
            (x - sp[i - 1].0, y - sp[i - 1].1)
        } else {
            (1.0, 0.0)
        };
        let seg = (dx * dx + dy * dy).sqrt().max(1e-6);
        let mut pressure = if o.simulate_pressure {
            let s = (seg / o.size.max(0.1)).min(1.0);
            let rp = (1.0 - s).min(1.0);
            (prev_pressure + (rp - prev_pressure) * (s * 0.275)).clamp(0.0, 1.0)
        } else {
            p_in.clamp(0.0, 1.0)
        };
        if o.thinning == 0.0 {
            pressure = 0.5;
        }
        prev_pressure = pressure;
        let mut r = o.size * (0.5 - o.thinning * (0.5 - pressure));
        // tapers
        let ease = |v: f32| if o.taper_cubic { 1.0 - (1.0 - v).powi(3) } else { v };
        if o.taper_start > 0.0 && len < o.taper_start {
            r *= ease((len / o.taper_start).clamp(0.0, 1.0)).max(0.05);
        }
        if o.taper_end > 0.0 && total - len < o.taper_end {
            r *= ease(((total - len) / o.taper_end).clamp(0.0, 1.0)).max(0.05);
        }
        let r = r.max(0.25);
        if let Some(k) = last_kept {
            if i + 1 < n && (x - k.0).powi(2) + (y - k.1).powi(2) < min_dist {
                continue;
            }
        }
        last_kept = Some((x, y));
        let (nx, ny) = (-dy / seg, dx / seg);
        out.push((x + nx * r, y + ny * r, x - nx * r, y - ny * r));
    }
    out
}

/// Radius at each kept outline sample (half the edge distance).
pub fn radius_of(edge: &(f32, f32, f32, f32)) -> f32 {
    (((edge.0 - edge.2).powi(2) + (edge.1 - edge.3).powi(2)).sqrt() * 0.5).max(0.25)
}

fn path_len(pts: &[(f32, f32)]) -> f32 {
    pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum()
}

/// Ramer-Douglas-Peucker simplification.
pub fn rdp(pts: &[(f32, f32)], eps: f32) -> Vec<(f32, f32)> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = (dx * dx + dy * dy).sqrt().max(1e-6);
    let mut best = (0.0, 0);
    for (i, p) in pts.iter().enumerate().skip(1).take(pts.len() - 2) {
        let d = ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / l;
        if d > best.0 {
            best = (d, i);
        }
    }
    if best.0 > eps {
        let mut l1 = rdp(&pts[..=best.1], eps);
        let l2 = rdp(&pts[best.1..], eps);
        l1.pop();
        l1.extend(l2);
        l1
    } else {
        vec![a, b]
    }
}

/// Shape snapping after the pen dwells still for INK_SHAPE_DWELL_MS (a small geometric
/// classifier).
pub fn recognize_shape(pts: &[Pt]) -> Option<(ShapeKind, (f32, f32), (f32, f32), Option<(f32, f32)>)> {
    if pts.len() < 4 {
        return None;
    }
    let xy: Vec<(f32, f32)> = pts.iter().map(|p| (p.x, p.y)).collect();
    let len = path_len(&xy);
    if len < 30.0 {
        return None;
    }
    let a = xy[0];
    let b = *xy.last().unwrap();
    let chord = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    if chord / len > 0.92 {
        return Some((ShapeKind::Line, a, b, None));
    }
    let closed = chord < 0.2 * len;
    if !closed {
        // Arrow: a long line followed by a short head
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in &xy {
        x0 = x0.min(p.0);
        y0 = y0.min(p.1);
        x1 = x1.max(p.0);
        y1 = y1.max(p.1);
    }
    let mut closed_pts = xy.clone();
    closed_pts.push(a);
    let simp = rdp(&closed_pts, 0.06 * len);
    let corners = simp.len().saturating_sub(1);
    match corners {
        3 => Some((ShapeKind::Triangle, simp[0], simp[1], Some(simp[2]))),
        4 | 5 => {
            // rectangle if the box is well filled by the path (perimeter ~ box perimeter)
            let box_perim = 2.0 * ((x1 - x0) + (y1 - y0));
            if (len / box_perim - 1.0).abs() < 0.2 {
                Some((ShapeKind::Rect, (x0, y0), (x1, y1), None))
            } else {
                Some((ShapeKind::Ellipse, (x0, y0), (x1, y1), None))
            }
        }
        _ => Some((ShapeKind::Ellipse, (x0, y0), (x1, y1), None)),
    }
}

/// True when the last points stayed within the dwell tolerance for the dwell time.
pub fn is_dwelling(pts: &[Pt], now: f64) -> bool {
    let Some(last) = pts.last() else { return false };
    if pts.len() < 6 {
        return false;
    }
    let start = now - INK_SHAPE_DWELL_MS;
    let mut oldest = now;
    for p in pts.iter().rev() {
        if ((p.x - last.x).powi(2) + (p.y - last.y).powi(2)).sqrt() > INK_SHAPE_DWELL_TOLERANCE {
            break;
        }
        oldest = p.t;
    }
    oldest <= start || (now - last.t >= INK_SHAPE_DWELL_MS && now - oldest >= INK_SHAPE_DWELL_MS)
}
