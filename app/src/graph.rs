//! Graph blocks: classify each typed expression (explicit-y, explicit-x, polar, parametric, implicit, inequality, point, explicit-z 3D
//! surface), draw it, find crossings, and fit regression models to tables (AICc model choice).

use crate::cas::{self, Env, Ex};
use eframe::egui::{self, Color32, Pos2, Stroke};

#[derive(Clone, Debug)]
pub enum Plot {
    ExplicitY(Ex),
    ExplicitX(Ex),
    Polar(Ex),
    Parametric(Ex, Ex),
    Implicit(Ex),
    Inequality(Ex, bool), // f(x,y) (lhs - rhs) and whether "<" (true) or ">"
    Point(f64, f64),
    Surface(Ex),
    Unsupported(String),
}

pub fn classify(text: &str) -> Plot {
    let t = text.trim().replace("θ", "theta").replace('≤', "<").replace('≥', ">").replace("<=", "<").replace(">=", ">");
    if t.is_empty() {
        return Plot::Unsupported("empty".into());
    }
    // point or parametric "(a, b)"
    if t.starts_with('(') && t.ends_with(')') && t.contains(',') {
        let inner = &t[1..t.len() - 1];
        let parts: Vec<&str> = inner.splitn(2, ',').collect();
        if let (Ok(a), Ok(b)) = (cas::parse(parts[0]), cas::parse(parts[1])) {
            let mut vs = vec![];
            cas::vars(&a, &mut vs);
            cas::vars(&b, &mut vs);
            if vs.is_empty() {
                return Plot::Point(cas::eval(&a, &Env::new()), cas::eval(&b, &Env::new()));
            }
            if vs.iter().all(|v| v == "t") {
                return Plot::Parametric(a, b);
            }
        }
    }
    for (op, less) in [('<', true), ('>', false)] {
        if let Some(i) = t.find(op) {
            if let (Ok(l), Ok(r)) = (cas::parse(&t[..i]), cas::parse(&t[i + 1..])) {
                return Plot::Inequality(Ex::Sub(Box::new(l), Box::new(r)), less);
            }
        }
    }
    let (lhs, rhs) = match t.find('=') {
        Some(i) => (t[..i].trim().to_string(), t[i + 1..].trim().to_string()),
        None => ("y".into(), t.clone()),
    };
    let lhs_c = lhs.replace(' ', "");
    let is_fn = lhs_c.len() == 4 && lhs_c.ends_with("(x)");
    let Ok(r) = cas::parse(&rhs) else { return Plot::Unsupported(format!("can't read {rhs}")) };
    let mut rv = vec![];
    cas::vars(&r, &mut rv);
    match lhs_c.as_str() {
        "y" if !rv.contains(&"y".to_string()) => return Plot::ExplicitY(r),
        _ if is_fn => return Plot::ExplicitY(r),
        "x" if !rv.contains(&"x".to_string()) => return Plot::ExplicitX(r),
        "r" if rv.iter().all(|v| v == "theta") => return Plot::Polar(r),
        "z" => return Plot::Surface(r),
        _ => {}
    }
    match cas::parse(&lhs) {
        Ok(l) => Plot::Implicit(Ex::Sub(Box::new(l), Box::new(r))),
        Err(e) => Plot::Unsupported(e),
    }
}

pub struct View {
    pub xmin: f64,
    pub xmax: f64,
    pub ymin: f64,
    pub ymax: f64,
    pub rect: egui::Rect,
}

impl View {
    pub fn to_screen(&self, x: f64, y: f64) -> Pos2 {
        let fx = (x - self.xmin) / (self.xmax - self.xmin);
        let fy = (y - self.ymin) / (self.ymax - self.ymin);
        Pos2::new(self.rect.left() + fx as f32 * self.rect.width(), self.rect.bottom() - fy as f32 * self.rect.height())
    }
    pub fn from_screen(&self, p: Pos2) -> (f64, f64) {
        let fx = ((p.x - self.rect.left()) / self.rect.width()) as f64;
        let fy = ((self.rect.bottom() - p.y) / self.rect.height()) as f64;
        (self.xmin + fx * (self.xmax - self.xmin), self.ymin + fy * (self.ymax - self.ymin))
    }
}

fn nice_step(range: f64) -> f64 {
    let raw = range / 8.0;
    let p = 10f64.powf(raw.log10().floor());
    let m = raw / p;
    p * if m < 1.5 { 1.0 } else if m < 3.5 { 2.0 } else if m < 7.5 { 5.0 } else { 10.0 }
}

pub fn c3(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Draw a 2D graph. Returns hover label (coordinates of a nearby crossing) if any.
pub fn draw_2d(p: &egui::Painter, v: &View, exprs: &[(Plot, Color32)], ink: Color32, faint: Color32, hover: Option<Pos2>) -> Option<String> {
    let r = v.rect;
    let step_x = nice_step(v.xmax - v.xmin);
    let step_y = nice_step(v.ymax - v.ymin);
    // grid
    let mut gx = (v.xmin / step_x).ceil() * step_x;
    while gx <= v.xmax {
        let a = v.to_screen(gx, v.ymin);
        let b = v.to_screen(gx, v.ymax);
        p.line_segment([a, b], Stroke::new(1.0, faint));
        if gx.abs() > 1e-9 {
            let o = v.to_screen(gx, 0.0f64.clamp(v.ymin, v.ymax));
            p.text(o + egui::vec2(0.0, 4.0), egui::Align2::CENTER_TOP, cas::fmt_num(gx), egui::FontId::proportional(11.0), ink.gamma_multiply(0.6));
        }
        gx += step_x;
    }
    let mut gy = (v.ymin / step_y).ceil() * step_y;
    while gy <= v.ymax {
        let a = v.to_screen(v.xmin, gy);
        let b = v.to_screen(v.xmax, gy);
        p.line_segment([a, b], Stroke::new(1.0, faint));
        if gy.abs() > 1e-9 {
            let o = v.to_screen(0.0f64.clamp(v.xmin, v.xmax), gy);
            p.text(o + egui::vec2(-4.0, 0.0), egui::Align2::RIGHT_CENTER, cas::fmt_num(gy), egui::FontId::proportional(11.0), ink.gamma_multiply(0.6));
        }
        gy += step_y;
    }
    // axes with arrows
    if v.ymin <= 0.0 && v.ymax >= 0.0 {
        let a = v.to_screen(v.xmin, 0.0);
        let b = v.to_screen(v.xmax, 0.0);
        p.arrow(a, b - a, Stroke::new(1.3, ink));
        p.text(b + egui::vec2(-8.0, 6.0), egui::Align2::CENTER_TOP, "x", egui::FontId::proportional(14.0), ink);
    }
    if v.xmin <= 0.0 && v.xmax >= 0.0 {
        let a = v.to_screen(0.0, v.ymin);
        let b = v.to_screen(0.0, v.ymax);
        p.arrow(a, b - a, Stroke::new(1.3, ink));
        p.text(b + egui::vec2(8.0, 6.0), egui::Align2::LEFT_TOP, "y", egui::FontId::proportional(14.0), ink);
    }
    let clip = p.with_clip_rect(r);
    let mut explicit: Vec<&Ex> = vec![];
    for (plot, col) in exprs {
        let st = Stroke::new(2.4, *col);
        match plot {
            Plot::ExplicitY(e) => {
                explicit.push(e);
                draw_fn(&clip, v, st, |x| {
                    let mut env = Env::new();
                    env.insert("x".into(), x);
                    cas::eval(e, &env)
                }, false);
            }
            Plot::ExplicitX(e) => {
                draw_fn(&clip, v, st, |y| {
                    let mut env = Env::new();
                    env.insert("y".into(), y);
                    cas::eval(e, &env)
                }, true);
            }
            Plot::Polar(e) => {
                let mut pts = vec![];
                for i in 0..=1440 {
                    let th = i as f64 / 1440.0 * 4.0 * std::f64::consts::PI;
                    let mut env = Env::new();
                    env.insert("theta".into(), th);
                    let rr = cas::eval(e, &env);
                    if rr.is_finite() {
                        pts.push(v.to_screen(rr * th.cos(), rr * th.sin()));
                    } else if pts.len() > 1 {
                        clip.line(std::mem::take(&mut pts), st);
                    }
                }
                if pts.len() > 1 {
                    clip.line(pts, st);
                }
            }
            Plot::Parametric(a, b) => {
                let mut pts = vec![];
                for i in 0..=1000 {
                    let t = -10.0 + 20.0 * i as f64 / 1000.0;
                    let mut env = Env::new();
                    env.insert("t".into(), t);
                    let (x, y) = (cas::eval(a, &env), cas::eval(b, &env));
                    if x.is_finite() && y.is_finite() {
                        pts.push(v.to_screen(x, y));
                    }
                }
                if pts.len() > 1 {
                    clip.line(pts, st);
                }
            }
            Plot::Implicit(f) => {
                for seg in marching_squares(f, v, 120) {
                    clip.line_segment([seg.0, seg.1], st);
                }
            }
            Plot::Inequality(f, less) => {
                let n = 70;
                let (cw, ch) = (r.width() / n as f32, r.height() / n as f32);
                let fill = col.gamma_multiply(0.18);
                for i in 0..n {
                    for j in 0..n {
                        let c = Pos2::new(r.left() + (i as f32 + 0.5) * cw, r.top() + (j as f32 + 0.5) * ch);
                        let (x, y) = v.from_screen(c);
                        let mut env = Env::new();
                        env.insert("x".into(), x);
                        env.insert("y".into(), y);
                        let val = cas::eval(f, &env);
                        if (val < 0.0) == *less && val.is_finite() {
                            clip.rect_filled(egui::Rect::from_center_size(c, egui::vec2(cw + 0.5, ch + 0.5)), 0.0, fill);
                        }
                    }
                }
                for seg in marching_squares(f, v, 120) {
                    clip.line_segment([seg.0, seg.1], Stroke::new(1.6, *col));
                }
            }
            Plot::Point(x, y) => {
                let c = v.to_screen(*x, *y);
                clip.circle_filled(c, 4.5, *col);
                clip.text(c + egui::vec2(7.0, -7.0), egui::Align2::LEFT_BOTTOM, format!("({}, {})", cas::fmt_num(*x), cas::fmt_num(*y)), egui::FontId::proportional(13.0), ink);
            }
            Plot::Surface(_) | Plot::Unsupported(_) => {}
        }
    }
    // crossings: x-intercepts and intersections of explicit curves
    let mut label = None;
    let mut marks: Vec<(f64, f64)> = vec![];
    for (i, a) in explicit.iter().enumerate() {
        let zero = Ex::Num(0.0);
        let others: Vec<&Ex> = explicit.iter().skip(i + 1).cloned().chain(std::iter::once(&zero)).collect();
        for b in others {
            let f = Ex::Sub(Box::new((*a).clone()), Box::new(b.clone()));
            for x in roots_in(&f, v.xmin, v.xmax) {
                let mut env = Env::new();
                env.insert("x".into(), x);
                let y = cas::eval(a, &env);
                if y.is_finite() && y >= v.ymin && y <= v.ymax {
                    marks.push((x, y));
                }
            }
        }
    }
    for (x, y) in marks {
        let c = v.to_screen(x, y);
        clip.circle_filled(c, 3.5, Color32::from_rgb(200, 160, 70));
        if let Some(h) = hover {
            if h.distance(c) < 10.0 {
                label = Some(format!("({}, {})", cas::fmt_num(x), cas::fmt_num(y)));
                clip.text(c + egui::vec2(8.0, -8.0), egui::Align2::LEFT_BOTTOM, label.clone().unwrap(), egui::FontId::proportional(13.0), ink);
            }
        }
    }
    label
}

fn roots_in(f: &Ex, a: f64, b: f64) -> Vec<f64> {
    let n = 600;
    let mut out = vec![];
    let ev = |x: f64| {
        let mut env = Env::new();
        env.insert("x".into(), x);
        cas::eval(f, &env)
    };
    let mut px = a;
    let mut py = ev(a);
    for i in 1..=n {
        let x = a + (b - a) * i as f64 / n as f64;
        let y = ev(x);
        if py.is_finite() && y.is_finite() && (py == 0.0 || py.signum() != y.signum()) && (py - y).abs() < 1e3 {
            let (mut lo, mut hi, mut flo) = (px, x, py);
            for _ in 0..50 {
                let m = 0.5 * (lo + hi);
                let fm = ev(m);
                if fm.signum() == flo.signum() {
                    lo = m;
                    flo = fm;
                } else {
                    hi = m;
                }
            }
            let r = 0.5 * (lo + hi);
            if out.last().map(|l: &f64| (r - l).abs() > 1e-6).unwrap_or(true) {
                out.push(r);
            }
        }
        px = x;
        py = y;
    }
    out
}

fn draw_fn(p: &egui::Painter, v: &View, st: Stroke, f: impl Fn(f64) -> f64, swap: bool) {
    let n = (if swap { v.rect.height() } else { v.rect.width() } as usize * 2).max(200);
    let (a, b) = if swap { (v.ymin, v.ymax) } else { (v.xmin, v.xmax) };
    let span = v.ymax - v.ymin;
    let mut pts: Vec<Pos2> = vec![];
    let mut prev: Option<f64> = None;
    for i in 0..=n {
        let t = a + (b - a) * i as f64 / n as f64;
        let y = f(t);
        let jump = prev.map(|py| (y - py).abs() > span * 2.0).unwrap_or(false);
        if !y.is_finite() || jump {
            if pts.len() > 1 {
                p.line(std::mem::take(&mut pts), st);
            }
            pts.clear();
        }
        if y.is_finite() {
            let y2 = y.clamp(v.ymin - span * 3.0, v.ymax + span * 3.0);
            pts.push(if swap { v.to_screen(y2, t) } else { v.to_screen(t, y2) });
        }
        prev = Some(y);
    }
    if pts.len() > 1 {
        p.line(pts, st);
    }
}

/// Marching squares on f(x,y)=0.
pub fn marching_squares(f: &Ex, v: &View, n: usize) -> Vec<(Pos2, Pos2)> {
    let mut vals = vec![vec![0.0f64; n + 1]; n + 1];
    for i in 0..=n {
        for j in 0..=n {
            let x = v.xmin + (v.xmax - v.xmin) * i as f64 / n as f64;
            let y = v.ymin + (v.ymax - v.ymin) * j as f64 / n as f64;
            let mut env = Env::new();
            env.insert("x".into(), x);
            env.insert("y".into(), y);
            vals[i][j] = cas::eval(f, &env);
        }
    }
    let pos = |i: f64, j: f64| {
        let x = v.xmin + (v.xmax - v.xmin) * i / n as f64;
        let y = v.ymin + (v.ymax - v.ymin) * j / n as f64;
        v.to_screen(x, y)
    };
    let mut segs = vec![];
    for i in 0..n {
        for j in 0..n {
            let c = [vals[i][j], vals[i + 1][j], vals[i + 1][j + 1], vals[i][j + 1]];
            if c.iter().any(|x| !x.is_finite()) {
                continue;
            }
            let corners = [(i as f64, j as f64), ((i + 1) as f64, j as f64), ((i + 1) as f64, (j + 1) as f64), (i as f64, (j + 1) as f64)];
            let mut hits = vec![];
            for k in 0..4 {
                let (a, b) = (c[k], c[(k + 1) % 4]);
                if (a < 0.0) != (b < 0.0) {
                    // reject sign flips through a pole
                    if (a - b).abs() > 1e6 {
                        continue;
                    }
                    let t = a / (a - b);
                    let (p0, p1) = (corners[k], corners[(k + 1) % 4]);
                    hits.push(pos(p0.0 + (p1.0 - p0.0) * t, p0.1 + (p1.1 - p0.1) * t));
                }
            }
            if hits.len() == 2 {
                segs.push((hits[0], hits[1]));
            } else if hits.len() == 4 {
                segs.push((hits[0], hits[1]));
                segs.push((hits[2], hits[3]));
            }
        }
    }
    segs
}

/// 3D surface z=f(x,y): grid mesh rotated by yaw/pitch, orthographic projection, painter's
/// algorithm, height-shaded faces, floor grid and box edges.
pub fn draw_3d(p: &egui::Painter, rect: egui::Rect, exprs: &[(Ex, Color32)], range: (f64, f64, f64, f64), yaw: f32, pitch: f32, ink: Color32) {
    let (xmin, xmax, ymin, ymax) = range;
    let n = 36;
    let clip = p.with_clip_rect(rect);
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    // gather z range
    let mut zs = vec![];
    let mut grids = vec![];
    for (e, col) in exprs {
        let mut g = vec![vec![f64::NAN; n + 1]; n + 1];
        for i in 0..=n {
            for j in 0..=n {
                let x = xmin + (xmax - xmin) * i as f64 / n as f64;
                let y = ymin + (ymax - ymin) * j as f64 / n as f64;
                let mut env = Env::new();
                env.insert("x".into(), x);
                env.insert("y".into(), y);
                let z = cas::eval(e, &env);
                g[i][j] = z;
                if z.is_finite() {
                    zs.push(z);
                }
            }
        }
        grids.push((g, *col));
    }
    let (zmin, zmax) = if zs.is_empty() { (-1.0, 1.0) } else { (zs.iter().cloned().fold(f64::MAX, f64::min), zs.iter().cloned().fold(f64::MIN, f64::max)) };
    let zspan = (zmax - zmin).max(1e-6);
    let scale = rect.width().min(rect.height()) * 0.36;
    let center = rect.center() + egui::vec2(0.0, rect.height() * 0.05);
    let proj = |x: f64, y: f64, z: f64| -> (Pos2, f32) {
        let u = ((x - xmin) / (xmax - xmin) * 2.0 - 1.0) as f32;
        let w = ((y - ymin) / (ymax - ymin) * 2.0 - 1.0) as f32;
        let h = (((z - zmin) / zspan) * 1.2 - 0.6) as f32;
        let rx = u * cy - w * sy;
        let rz = u * sy + w * cy;
        let ry = h * cp - rz * sp;
        let depth = h * sp + rz * cp;
        (Pos2::new(center.x + rx * scale, center.y - ry * scale), depth)
    };
    // floor grid
    let floor = zmin;
    for k in 0..=8 {
        let t = k as f64 / 8.0;
        let x = xmin + (xmax - xmin) * t;
        let y = ymin + (ymax - ymin) * t;
        clip.line_segment([proj(x, ymin, floor).0, proj(x, ymax, floor).0], Stroke::new(0.8, ink.gamma_multiply(0.15)));
        clip.line_segment([proj(xmin, y, floor).0, proj(xmax, y, floor).0], Stroke::new(0.8, ink.gamma_multiply(0.15)));
    }
    // box edges
    for (a, b) in [((xmin, ymin), (xmin, ymax)), ((xmin, ymin), (xmax, ymin))] {
        clip.line_segment([proj(a.0, a.1, zmin).0, proj(a.0, a.1, zmax).0], Stroke::new(1.0, ink.gamma_multiply(0.3)));
        clip.line_segment([proj(b.0, b.1, zmin).0, proj(b.0, b.1, zmax).0], Stroke::new(1.0, ink.gamma_multiply(0.3)));
    }
    let mut faces: Vec<(f32, [Pos2; 4], Color32)> = vec![];
    for (g, col) in &grids {
        for i in 0..n {
            for j in 0..n {
                let zz = [g[i][j], g[i + 1][j], g[i + 1][j + 1], g[i][j + 1]];
                if zz.iter().any(|z| !z.is_finite()) {
                    continue;
                }
                let xs = [i, i + 1, i + 1, i];
                let ys = [j, j, j + 1, j + 1];
                let mut q = [Pos2::ZERO; 4];
                let mut d = 0.0;
                for k in 0..4 {
                    let x = xmin + (xmax - xmin) * xs[k] as f64 / n as f64;
                    let y = ymin + (ymax - ymin) * ys[k] as f64 / n as f64;
                    let (pp, dd) = proj(x, y, zz[k]);
                    q[k] = pp;
                    d += dd;
                }
                let h = ((zz.iter().sum::<f64>() / 4.0 - zmin) / zspan) as f32;
                let shade = 0.55 + 0.45 * h;
                let c = Color32::from_rgb((col.r() as f32 * shade + 255.0 * (1.0 - shade) * 0.35) as u8, (col.g() as f32 * shade + 255.0 * (1.0 - shade) * 0.35) as u8, (col.b() as f32 * shade + 255.0 * (1.0 - shade) * 0.35) as u8);
                faces.push((d, q, c));
            }
        }
    }
    faces.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, q, c) in faces {
        clip.add(egui::Shape::convex_polygon(q.to_vec(), c, Stroke::new(0.4, c.gamma_multiply(0.7))));
    }
    let (o, _) = proj(xmax, ymin, zmin);
    clip.text(o + egui::vec2(6.0, 4.0), egui::Align2::LEFT_TOP, "x", egui::FontId::proportional(13.0), ink);
    let (o, _) = proj(xmin, ymax, zmin);
    clip.text(o + egui::vec2(-6.0, 4.0), egui::Align2::RIGHT_TOP, "y", egui::FontId::proportional(13.0), ink);
    let (o, _) = proj(xmin, ymin, zmax);
    clip.text(o + egui::vec2(0.0, -4.0), egui::Align2::CENTER_BOTTOM, "z", egui::FontId::proportional(13.0), ink);
}

// ---------------- regression (table -> best-fit curve) ----------------

#[derive(Clone, Debug)]
pub struct Fit {
    pub kind: String,
    pub expression: String,
    pub coefficients: Vec<f64>,
    pub r2: f64,
}

pub const MODELS_2D: [&str; 11] = ["auto", "linear", "polynomial-2", "polynomial-3", "polynomial-4", "polynomial-5", "polynomial-6", "exponential", "logarithmic", "power", "sine"];

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

/// R² = 1 - SSE/SST, clamped at 0; 1 when SST = 0.
fn r_squared(y: &[f64], pred: &[f64]) -> f64 {
    let m = mean(y);
    let sst: f64 = y.iter().map(|v| (v - m).powi(2)).sum();
    let sse: f64 = y.iter().zip(pred).map(|(a, b)| (a - b).powi(2)).sum();
    if sst == 0.0 {
        return 1.0;
    }
    let r = 1.0 - sse / sst;
    if r.is_finite() { r.max(0.0) } else { f64::NEG_INFINITY }
}

fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for c in 0..n {
        let piv = (c..n).max_by(|i, j| a[*i][c].abs().partial_cmp(&a[*j][c].abs()).unwrap())?;
        if a[piv][c].abs() < 1e-14 {
            return None;
        }
        a.swap(c, piv);
        b.swap(c, piv);
        for r in (c + 1)..n {
            let f = a[r][c] / a[c][c];
            for k in c..n {
                a[r][k] -= f * a[c][k];
            }
            b[r] -= f * b[c];
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let mut s = b[r];
        for k in (r + 1)..n {
            s -= a[r][k] * x[k];
        }
        x[r] = s / a[r][r];
    }
    Some(x)
}

fn f4(v: f64) -> String {
    cas::fmt_num((v * 10000.0).round() / 10000.0)
}

pub fn fit_linear(p: &[(f64, f64)]) -> Option<Fit> {
    let n = p.len() as f64;
    if p.len() < 2 {
        return None;
    }
    let sx: f64 = p.iter().map(|q| q.0).sum();
    let sy: f64 = p.iter().map(|q| q.1).sum();
    let sxy: f64 = p.iter().map(|q| q.0 * q.1).sum();
    let sxx: f64 = p.iter().map(|q| q.0 * q.0).sum();
    let d = n * sxx - sx * sx;
    if d.abs() < 1e-12 {
        return None;
    }
    let m = (n * sxy - sx * sy) / d;
    let c = (sy - m * sx) / n;
    let r2 = r_squared(&p.iter().map(|q| q.1).collect::<Vec<_>>(), &p.iter().map(|q| m * q.0 + c).collect::<Vec<_>>());
    Some(Fit { kind: "linear".into(), expression: format!("y = {}x {} {}", f4(m), if c >= 0.0 { "+" } else { "-" }, f4(c.abs())), coefficients: vec![m, c], r2 })
}

pub fn fit_poly(p: &[(f64, f64)], deg: usize) -> Option<Fit> {
    if p.len() < deg + 1 {
        return None;
    }
    let k = deg + 1;
    let mut a = vec![vec![0.0; k]; k];
    let mut b = vec![0.0; k];
    for &(x, y) in p {
        for i in 0..k {
            b[i] += y * x.powi(i as i32);
            for j in 0..k {
                a[i][j] += x.powi((i + j) as i32);
            }
        }
    }
    let c = solve_linear(a, b)?;
    if c.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let pred: Vec<f64> = p.iter().map(|q| c.iter().enumerate().map(|(i, ci)| ci * q.0.powi(i as i32)).sum()).collect();
    let r2 = r_squared(&p.iter().map(|q| q.1).collect::<Vec<_>>(), &pred);
    let mut parts = vec![];
    for i in (0..k).rev() {
        if c[i].abs() < 1e-10 {
            continue;
        }
        let mag = f4(c[i].abs());
        let t = match i {
            0 => mag,
            1 => format!("{mag}x"),
            _ => format!("{mag}x^{i}"),
        };
        if parts.is_empty() {
            parts.push(if c[i] < 0.0 { format!("-{t}") } else { t });
        } else {
            parts.push(format!("{} {t}", if c[i] < 0.0 { "-" } else { "+" }));
        }
    }
    Some(Fit { kind: format!("polynomial-{deg}"), expression: format!("y = {}", if parts.is_empty() { "0".into() } else { parts.join(" ") }), coefficients: c, r2 })
}

pub fn fit_exponential(p: &[(f64, f64)]) -> Option<Fit> {
    let q: Vec<(f64, f64)> = p.iter().filter(|q| q.1 > 0.0).map(|q| (q.0, q.1.ln())).collect();
    let l = fit_linear(&q)?;
    let (b, a) = (l.coefficients[0], l.coefficients[1].exp());
    let pts: Vec<&(f64, f64)> = p.iter().filter(|q| q.1 > 0.0).collect();
    let r2 = r_squared(&pts.iter().map(|q| q.1).collect::<Vec<_>>(), &pts.iter().map(|q| a * (b * q.0).exp()).collect::<Vec<_>>());
    Some(Fit { kind: "exponential".into(), expression: format!("y = {}e^({}x)", f4(a), f4(b)), coefficients: vec![a, b], r2 })
}

pub fn fit_log(p: &[(f64, f64)]) -> Option<Fit> {
    let q: Vec<(f64, f64)> = p.iter().filter(|q| q.0 > 0.0).map(|q| (q.0.ln(), q.1)).collect();
    let l = fit_linear(&q)?;
    let (a, b) = (l.coefficients[0], l.coefficients[1]);
    let pts: Vec<&(f64, f64)> = p.iter().filter(|q| q.0 > 0.0).collect();
    let r2 = r_squared(&pts.iter().map(|q| q.1).collect::<Vec<_>>(), &pts.iter().map(|q| a * q.0.ln() + b).collect::<Vec<_>>());
    Some(Fit { kind: "logarithmic".into(), expression: format!("y = {}ln(x) {} {}", f4(a), if b >= 0.0 { "+" } else { "-" }, f4(b.abs())), coefficients: vec![a, b], r2 })
}

pub fn fit_power(p: &[(f64, f64)]) -> Option<Fit> {
    let q: Vec<(f64, f64)> = p.iter().filter(|q| q.0 > 0.0 && q.1 > 0.0).map(|q| (q.0.ln(), q.1.ln())).collect();
    let l = fit_linear(&q)?;
    let (b, a) = (l.coefficients[0], l.coefficients[1].exp());
    let pts: Vec<&(f64, f64)> = p.iter().filter(|q| q.0 > 0.0 && q.1 > 0.0).collect();
    let r2 = r_squared(&pts.iter().map(|q| q.1).collect::<Vec<_>>(), &pts.iter().map(|q| a * q.0.powf(b)).collect::<Vec<_>>());
    Some(Fit { kind: "power".into(), expression: format!("y = {}x^({})", f4(a), f4(b)), coefficients: vec![a, b], r2 })
}

/// Sine fit y = a sin(bx + c) + d: initial guess from zero crossings, then 1000 steps of
/// gradient descent with learning rate 0.01.
pub fn fit_sine(p: &[(f64, f64)]) -> Option<Fit> {
    let n = p.len();
    if n < 4 {
        return None;
    }
    let ys: Vec<f64> = p.iter().map(|q| q.1).collect();
    let xs: Vec<f64> = p.iter().map(|q| q.0).collect();
    let m = mean(&ys);
    let (mx, mn) = (ys.iter().cloned().fold(f64::MIN, f64::max), ys.iter().cloned().fold(f64::MAX, f64::min));
    let crossings = ys.windows(2).filter(|w| (w[0] - m) * (w[1] - m) < 0.0).count();
    let span = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
    let half = crossings as f64 / 2.0;
    let mut d = [(mx - mn) / 2.0, if half > 0.0 { 2.0 * std::f64::consts::PI * half / span } else { 2.0 * std::f64::consts::PI / span }, 0.0, m];
    for _ in 0..1000 {
        let mut g = [0.0; 4];
        for i in 0..n {
            let (x, y) = (xs[i], ys[i]);
            let arg = d[1] * x + d[2];
            let (s, c) = arg.sin_cos();
            let r = d[0] * s + d[3] - y;
            g[0] += r * s;
            g[1] += r * d[0] * x * c;
            g[2] += r * d[0] * c;
            g[3] += r;
        }
        for k in 0..4 {
            d[k] -= 0.01 * g[k] / n as f64;
        }
    }
    let tau = 2.0 * std::f64::consts::PI;
    d[2] = (d[2] % tau + tau) % tau;
    if d[0] < 0.0 {
        d[0] = -d[0];
        d[2] += std::f64::consts::PI;
    }
    let pred: Vec<f64> = xs.iter().map(|x| d[0] * (d[1] * x + d[2]).sin() + d[3]).collect();
    let r2 = r_squared(&ys, &pred);
    Some(Fit { kind: "sine".into(), expression: format!("y = {}sin({}x + {}) {} {}", f4(d[0]), f4(d[1]), f4(d[2]), if d[3] >= 0.0 { "+" } else { "-" }, f4(d[3].abs())), coefficients: d.to_vec(), r2 })
}

fn valid(f: &Option<Fit>) -> bool {
    f.as_ref().map(|f| f.r2.is_finite() && f.coefficients.iter().all(|c| c.is_finite())).unwrap_or(false)
}

/// "Auto (best fit)": every model, scored by AICc = n ln(max(1-R², 1e-12)) + 2k + 2k(k+1)/(n-k-1);
/// keep models within 2 of the best, then prefer fewer coefficients, then higher R².
pub fn fit_auto(p: &[(f64, f64)]) -> Option<Fit> {
    let mut cands: Vec<Fit> = vec![];
    let mut push = |f: Option<Fit>| {
        if valid(&f) {
            cands.push(f.unwrap())
        }
    };
    push(fit_linear(p));
    for deg in 2..=6 {
        push(fit_poly(p, deg));
    }
    push(fit_exponential(p));
    push(fit_log(p));
    push(fit_power(p));
    push(fit_sine(p));
    if cands.is_empty() {
        return None;
    }
    let n = p.len() as f64;
    let scores: Vec<f64> = cands
        .iter()
        .map(|f| {
            let k = f.coefficients.len() as f64;
            if n - k - 1.0 <= 0.0 { f64::INFINITY } else { n * (1.0 - f.r2).max(1e-12).ln() + 2.0 * k + 2.0 * k * (k + 1.0) / (n - k - 1.0) }
        })
        .collect();
    let best = scores.iter().cloned().fold(f64::INFINITY, f64::min);
    let mut keep: Vec<Fit> = if best == f64::INFINITY { cands.clone() } else { cands.iter().zip(&scores).filter(|(_, s)| **s <= best + 2.0).map(|(f, _)| f.clone()).collect() };
    keep.sort_by(|a, b| a.coefficients.len().cmp(&b.coefficients.len()).then(b.r2.partial_cmp(&a.r2).unwrap()));
    let mut f = keep.remove(0);
    f.kind = format!("auto ({})", f.kind);
    Some(f)
}

pub fn fit(model: &str, p: &[(f64, f64)]) -> Option<Fit> {
    let f = match model {
        "linear" => fit_linear(p),
        "polynomial-2" => fit_poly(p, 2),
        "polynomial-3" => fit_poly(p, 3),
        "polynomial-4" => fit_poly(p, 4),
        "polynomial-5" => fit_poly(p, 5),
        "polynomial-6" => fit_poly(p, 6),
        "exponential" => fit_exponential(p),
        "logarithmic" => fit_log(p),
        "power" => fit_power(p),
        "sine" => fit_sine(p),
        _ => fit_auto(p),
    };
    if valid(&f) { f } else { None }
}

/// Evaluate a fitted model at x.
pub fn fit_eval(f: &Fit, x: f64) -> f64 {
    let c = &f.coefficients;
    let k = f.kind.trim_start_matches("auto (").trim_end_matches(')');
    match k {
        "linear" => c[0] * x + c[1],
        "exponential" => c[0] * (c[1] * x).exp(),
        "logarithmic" => c[0] * x.ln() + c[1],
        "power" => c[0] * x.powf(c[1]),
        "sine" => c[0] * (c[1] * x + c[2]).sin() + c[3],
        _ => c.iter().enumerate().map(|(i, ci)| ci * x.powi(i as i32)).sum(),
    }
}
