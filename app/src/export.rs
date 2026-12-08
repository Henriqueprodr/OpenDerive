//! Export a page (or notebook) as LaTeX, PDF, SVG or PNG. Files are streamed in chunks of at
//! most 4 MiB with ordered offsets to a staging file, then renamed into place.

use crate::cas;
use crate::graph::{self, Plot};
use crate::ink;
use crate::model::*;
use std::io::Write;

// ---- export sessions: limits ----
pub const EXPORT_CHUNK_MAX: usize = 4194304; // append: chunk ≤ 4 MiB
pub const EXPORT_TOTAL_MAX: u64 = 4294967296; // begin: declared size ≤ 4 GiB
pub const EXPORT_MAX_SESSIONS_PER_OWNER: usize = 4; // begin: refuses when > 3 already open
pub const EXPORT_ABANDON_SECS: u64 = 300; // sessions untouched this long are dropped
pub const EXPORT_WRITE_BUFFER: usize = 8192; // BufWriter capacity
pub const EXPORT_STAGING_NAME_MAX: usize = 255; // staging file names are trimmed to 255 bytes
pub const EXPORT_FILE_MODE: u32 = 438; // 0o666, create_new

struct Session {
    owner: String,
    target: std::path::PathBuf,
    staging: std::path::PathBuf,
    writer: std::io::BufWriter<std::fs::File>,
    declared: u64,
    written: u64,
    last_touch: std::time::Instant,
}

/// Export sessions: begin → append (ordered offsets) → finish (size check,
/// flush, fsync, rename) or abort (delete staging). Abandoned sessions are evicted on begin.
#[derive(Default)]
pub struct ExportSessions {
    next: u64,
    sessions: std::collections::HashMap<String, Session>,
}

impl ExportSessions {
    pub fn new() -> Self {
        ExportSessions { next: 1, sessions: Default::default() } // ids start at 1
    }

    fn evict_abandoned(&mut self) {
        let stale: Vec<String> = self.sessions.iter().filter(|(_, s)| s.last_touch.elapsed().as_secs() >= EXPORT_ABANDON_SECS).map(|(k, _)| k.clone()).collect();
        for k in stale {
            if let Some(s) = self.sessions.remove(&k) {
                drop(s.writer);
                let _ = std::fs::remove_file(&s.staging);
            }
        }
    }

    pub fn begin(&mut self, owner: &str, target: &std::path::Path, declared: u64) -> std::io::Result<String> {
        use std::io::{Error, ErrorKind};
        if declared > EXPORT_TOTAL_MAX {
            return Err(Error::new(ErrorKind::InvalidInput, "export is larger than 4 GiB"));
        }
        self.evict_abandoned();
        if self.sessions.values().filter(|s| s.owner == owner).count() >= EXPORT_MAX_SESSIONS_PER_OWNER {
            return Err(Error::new(ErrorKind::Other, "too many exports in progress"));
        }
        let id = self.next;
        self.next += 1;
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let base = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "export".into());
        let mut name = format!(".{base}.{id}-{nanos}.part");
        while name.len() > EXPORT_STAGING_NAME_MAX {
            let cut = name.char_indices().rev().nth(1).map(|(i, _)| i).unwrap_or(0);
            name.truncate(cut);
        }
        let staging = target.parent().map(|p| p.join(&name)).unwrap_or_else(|| std::path::PathBuf::from(&name));
        let mut oo = std::fs::OpenOptions::new();
        oo.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            oo.mode(EXPORT_FILE_MODE);
        }
        let file = oo.open(&staging)?;
        let key = format!("{id}");
        self.sessions.insert(key.clone(), Session {
            owner: owner.into(),
            target: target.to_path_buf(),
            staging,
            writer: std::io::BufWriter::with_capacity(EXPORT_WRITE_BUFFER, file),
            declared,
            written: 0,
            last_touch: std::time::Instant::now(),
        });
        Ok(key)
    }

    pub fn append(&mut self, id: &str, offset: u64, chunk: &[u8]) -> std::io::Result<()> {
        use std::io::{Error, ErrorKind};
        if chunk.len() > EXPORT_CHUNK_MAX {
            return Err(Error::new(ErrorKind::InvalidInput, format!("export chunk too large: {}", chunk.len())));
        }
        let s = self.sessions.get_mut(id).ok_or_else(|| Error::new(ErrorKind::NotFound, "unknown export session"))?;
        if offset != s.written {
            return Err(Error::new(ErrorKind::InvalidInput, format!("export chunk out of order: expected offset {}", s.written)));
        }
        if s.written + chunk.len() as u64 > s.declared {
            return Err(Error::new(ErrorKind::InvalidInput, "invalid export offset"));
        }
        let r = s.writer.write_all(chunk);
        if r.is_err() {
            self.abort(id);
            return r;
        }
        s.written += chunk.len() as u64;
        s.last_touch = std::time::Instant::now();
        Ok(())
    }

    pub fn finish(&mut self, id: &str) -> std::io::Result<std::path::PathBuf> {
        use std::io::{Error, ErrorKind};
        let mut s = self.sessions.remove(id).ok_or_else(|| Error::new(ErrorKind::NotFound, "unknown export session"))?;
        let res = (|| {
            if s.written != s.declared {
                return Err(Error::new(ErrorKind::InvalidData, format!("export size mismatch: wrote {} of {}", s.written, s.declared)));
            }
            s.writer.flush()?;
            s.writer.get_ref().sync_all()?;
            std::fs::rename(&s.staging, &s.target)
        })();
        if res.is_err() {
            let _ = std::fs::remove_file(&s.staging);
        }
        res.map(|_| s.target.clone())
    }

    pub fn abort(&mut self, id: &str) {
        if let Some(s) = self.sessions.remove(id) {
            drop(s.writer);
            let _ = std::fs::remove_file(&s.staging);
        }
    }
}

/// Whole-file export through one session: begin with the size, append ≤4 MiB chunks in order, finish.
pub fn write_staged(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut sessions = ExportSessions::new();
    let id = sessions.begin("main", path, bytes.len() as u64)?;
    let mut off = 0usize;
    while off < bytes.len() {
        let end = (off + EXPORT_CHUNK_MAX).min(bytes.len());
        if let Err(e) = sessions.append(&id, off as u64, &bytes[off..end]) {
            sessions.abort(&id);
            return Err(e);
        }
        off = end;
    }
    sessions.finish(&id).map(|_| ())
}

fn stroke_polygon(pts: &[Pt], style: PenStyle, width: f32) -> Vec<(f32, f32)> {
    let o = ink::ink_options(style, width, ink::has_real_pressure(pts));
    let e = ink::outline(pts, &o);
    let mut poly: Vec<(f32, f32)> = e.iter().map(|q| (q.0, q.1)).collect();
    poly.extend(e.iter().rev().map(|q| (q.2, q.3)));
    poly
}

fn graph_polylines(exprs: &[GraphExpr], el: &Element, w: f32, h: f32, xr: (f64, f64), yr: (f64, f64)) -> Vec<(Vec<(f32, f32)>, [u8; 3])> {
    let mut out = vec![];
    for g in exprs.iter().filter(|g| g.visible) {
        if let Plot::ExplicitY(e) = graph::classify(&g.text) {
            let mut cur = vec![];
            for i in 0..=300 {
                let x = xr.0 + (xr.1 - xr.0) * i as f64 / 300.0;
                let mut env = cas::Env::new();
                env.insert("x".into(), x);
                let y = cas::eval(&e, &env);
                if y.is_finite() && y >= yr.0 && y <= yr.1 {
                    cur.push((el.x + ((x - xr.0) / (xr.1 - xr.0)) as f32 * w, el.y + h - ((y - yr.0) / (yr.1 - yr.0)) as f32 * h));
                } else if cur.len() > 1 {
                    out.push((std::mem::take(&mut cur), g.color));
                } else {
                    cur.clear();
                }
            }
            if cur.len() > 1 {
                out.push((cur, g.color));
            }
        }
    }
    out
}

// ------------------------------- SVG -------------------------------

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn to_svg(page: &Page) -> String {
    let h = page.content_bottom().max(PAGE_HEIGHT);
    let mut s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{PAGE_WIDTH}\" height=\"{h}\" viewBox=\"0 0 {PAGE_WIDTH} {h}\">\n<rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n");
    if page.paper == Paper::Ruled {
        let mut y = RULED_SPACING * 2.0;
        while y < h {
            s.push_str(&format!("<line x1=\"0\" y1=\"{y}\" x2=\"{PAGE_WIDTH}\" y2=\"{y}\" stroke=\"#e3e6ea\"/>\n"));
            y += RULED_SPACING;
        }
        s.push_str(&format!("<line x1=\"{RULED_MARGIN_X}\" y1=\"0\" x2=\"{RULED_MARGIN_X}\" y2=\"{h}\" stroke=\"#f3c4c4\"/>\n"));
    }
    for el in &page.elements {
        match &el.kind {
            ElementKind::Stroke { pts, style, color, width } => {
                let poly = stroke_polygon(pts, *style, *width);
                if poly.len() < 3 {
                    continue;
                }
                let d: Vec<String> = poly.iter().map(|p| format!("{:.1},{:.1}", p.0, p.1)).collect();
                let op = color[3] as f32 / 255.0 * if *style == PenStyle::Highlighter { 0.4 } else { 1.0 };
                s.push_str(&format!("<polygon points=\"{}\" fill=\"rgb({},{},{})\" fill-opacity=\"{:.2}\"/>\n", d.join(" "), color[0], color[1], color[2], op));
            }
            ElementKind::Shape { kind, a, b, c, color, width } => {
                let st = format!("stroke=\"rgb({},{},{})\" stroke-width=\"{width}\" fill=\"none\"", color[0], color[1], color[2]);
                match kind {
                    ShapeKind::Line | ShapeKind::Arrow => s.push_str(&format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" {st}/>\n", a.0, a.1, b.0, b.1)),
                    ShapeKind::Rect => s.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" {st}/>\n", a.0.min(b.0), a.1.min(b.1), (b.0 - a.0).abs(), (b.1 - a.1).abs())),
                    ShapeKind::Ellipse => s.push_str(&format!("<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" {st}/>\n", (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, (b.0 - a.0).abs() / 2.0, (b.1 - a.1).abs() / 2.0)),
                    ShapeKind::Triangle => {
                        let c = c.unwrap_or(*b);
                        s.push_str(&format!("<polygon points=\"{},{} {},{} {},{}\" {st}/>\n", a.0, a.1, b.0, b.1, c.0, c.1));
                    }
                }
            }
            ElementKind::Text { text, size, color, .. } => {
                for (i, line) in text.lines().enumerate() {
                    s.push_str(&format!("<text x=\"{}\" y=\"{}\" font-family=\"Helvetica, Arial\" font-size=\"{size}\" fill=\"rgb({},{},{})\">{}</text>\n", el.x, el.y + size * (i as f32 + 1.0) * 1.2, color[0], color[1], color[2], esc(line)));
                }
            }
            ElementKind::Code { code, w, output, .. } => {
                let b = el.bounds();
                s.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{}\" rx=\"8\" fill=\"#f5f6f7\" stroke=\"#dddddd\"/>\n", el.x, el.y, b.h));
                for (i, line) in code.lines().chain(output.lines()).enumerate() {
                    s.push_str(&format!("<text x=\"{}\" y=\"{}\" font-family=\"Menlo, monospace\" font-size=\"14\">{}</text>\n", el.x + 12.0, el.y + 30.0 + i as f32 * 20.0, esc(line)));
                }
            }
            ElementKind::Graph { exprs, w, h, xmin, xmax, ymin, ymax, three_d, .. } => {
                s.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#cccccc\"/>\n", el.x, el.y));
                if !three_d {
                    for (pl, c) in graph_polylines(exprs, el, *w, *h, (*xmin, *xmax), (*ymin, *ymax)) {
                        let d: Vec<String> = pl.iter().map(|p| format!("{:.1},{:.1}", p.0, p.1)).collect();
                        s.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"rgb({},{},{})\" stroke-width=\"2.4\"/>\n", d.join(" "), c[0], c[1], c[2]));
                    }
                }
                for (i, g) in exprs.iter().enumerate() {
                    s.push_str(&format!("<text x=\"{}\" y=\"{}\" font-size=\"14\" fill=\"rgb({},{},{})\">{}</text>\n", el.x + 8.0, el.y + 18.0 + i as f32 * 18.0, g.color[0], g.color[1], g.color[2], esc(&g.text)));
                }
            }
            ElementKind::Image { png_b64, w, h, .. } => {
                s.push_str(&format!("<image x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{h}\" href=\"data:image/png;base64,{png_b64}\"/>\n", el.x, el.y));
            }
        }
    }
    s.push_str("</svg>\n");
    s
}

// ------------------------------- LaTeX -------------------------------

fn tex_escape(s: &str) -> String {
    s.replace('\\', "\\textbackslash{}").replace('&', "\\&").replace('%', "\\%").replace('$', "\\$").replace('#', "\\#").replace('_', "\\_").replace('{', "\\{").replace('}', "\\}")
}

pub fn to_latex(pages: &[&Page]) -> String {
    let mut s = String::from("\\documentclass{article}\n\\usepackage{amsmath,amssymb}\n\\usepackage{pgfplots}\n\\pgfplotsset{compat=1.18}\n\\begin{document}\n");
    for page in pages {
        s.push_str(&format!("\\section*{{{}}}\n", tex_escape(&page.title)));
        // order elements and verdict lines top to bottom
        let mut items: Vec<(f32, String)> = vec![];
        for el in &page.elements {
            match &el.kind {
                ElementKind::Text { text, .. } => {
                    let body = text.lines().map(|l| {
                        if l.contains('=') && cas::parse_statement(l).is_ok() && l.chars().filter(|c| c.is_alphabetic()).count() < 8 {
                            format!("\\[ {} \\]", latex_line(l))
                        } else {
                            tex_escape(l)
                        }
                    }).collect::<Vec<_>>().join("\\\\\n");
                    items.push((el.y, format!("{body}\n")));
                }
                ElementKind::Graph { exprs, xmin, xmax, ymin, ymax, three_d, .. } => {
                    let mut g = String::from("\\begin{center}\\begin{tikzpicture}\n");
                    if *three_d {
                        g.push_str(&format!("\\begin{{axis}}[view={{35}}{{30}}, domain={xmin}:{xmax}, y domain={ymin}:{ymax}]\n"));
                        for e in exprs {
                            if let Plot::Surface(x) = graph::classify(&e.text) {
                                g.push_str(&format!("\\addplot3[surf] {{{}}};\n", pgf(&x)));
                            }
                        }
                    } else {
                        g.push_str(&format!("\\begin{{axis}}[axis lines=middle, xmin={xmin}, xmax={xmax}, ymin={ymin}, ymax={ymax}, samples=200]\n"));
                        for e in exprs {
                            if let Plot::ExplicitY(x) = graph::classify(&e.text) {
                                g.push_str(&format!("\\addplot[thick, domain={xmin}:{xmax}] {{{}}};\n", pgf(&x)));
                            }
                        }
                    }
                    g.push_str("\\end{axis}\n\\end{tikzpicture}\\end{center}\n");
                    items.push((el.y, g));
                }
                ElementKind::Code { code, lang, .. } => items.push((el.y, format!("% code ({lang})\n\\begin{{verbatim}}\n{code}\n\\end{{verbatim}}\n"))),
                _ => {}
            }
        }
        for v in &page.verdicts {
            if !v.text.is_empty() {
                items.push((v.bounds.y, format!("\\[ {} \\]\n", if v.latex.is_empty() { latex_line(&v.text) } else { v.latex.clone() })));
            }
        }
        items.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for (_, t) in items {
            s.push_str(&t);
            s.push('\n');
        }
    }
    s.push_str("\\end{document}\n");
    s
}

fn latex_line(l: &str) -> String {
    match cas::parse_statement(l) {
        Ok(st) => match &st.rhs {
            Some(r) => format!("{} = {}", cas::to_latex(&st.lhs), cas::to_latex(r)),
            None => cas::to_latex(&st.lhs),
        },
        Err(_) => tex_escape(l),
    }
}

fn pgf(e: &cas::Ex) -> String {
    let t = cas::to_text(e);
    t.replace("ln(", "ln(").replace("pi", "pi")
}

// ------------------------------- PDF -------------------------------

const PT: f32 = 0.5; // 1080 px page -> 540 pt wide

struct PdfObj(String, Option<Vec<u8>>);

fn pdf_text(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '(' => "\\(".to_string(),
            ')' => "\\)".to_string(),
            '\\' => "\\\\".to_string(),
            c if (c as u32) < 128 => c.to_string(),
            '²' => "^2".into(),
            '³' => "^3".into(),
            '×' => "x".into(),
            '÷' => "/".into(),
            '−' | '–' => "-".into(),
            _ => "?".into(),
        })
        .collect()
}

fn page_content(page: &Page, h_px: f32, images: &mut Vec<(String, u32, u32, Vec<u8>)>) -> String {
    let mut c = String::new();
    let tx = |x: f32| x * PT;
    let ty = |y: f32| (h_px - y) * PT;
    if page.paper == Paper::Ruled {
        c.push_str("0.89 0.9 0.92 RG 0.5 w\n");
        let mut y = RULED_SPACING * 2.0;
        while y < h_px {
            c.push_str(&format!("0 {:.2} m {:.2} {:.2} l S\n", ty(y), tx(PAGE_WIDTH), ty(y)));
            y += RULED_SPACING;
        }
        c.push_str(&format!("0.95 0.77 0.77 RG {:.2} 0 m {:.2} {:.2} l S\n", tx(RULED_MARGIN_X), tx(RULED_MARGIN_X), ty(0.0)));
    }
    for el in &page.elements {
        match &el.kind {
            ElementKind::Image { png_b64, w, h, .. } => {
                use base64::Engine;
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(png_b64) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let rgb = img.to_rgb8();
                        let name = format!("Im{}", images.len() + 1);
                        c.push_str(&format!("q {:.2} 0 0 {:.2} {:.2} {:.2} cm /{name} Do Q\n", w * PT, h * PT, tx(el.x), ty(el.y + h)));
                        images.push((name, rgb.width(), rgb.height(), rgb.into_raw()));
                    }
                }
            }
            ElementKind::Stroke { pts, style, color, width } => {
                let poly = stroke_polygon(pts, *style, *width);
                if poly.len() < 3 {
                    continue;
                }
                c.push_str(&format!("{:.3} {:.3} {:.3} rg\n", color[0] as f32 / 255.0, color[1] as f32 / 255.0, color[2] as f32 / 255.0));
                if *style == PenStyle::Highlighter {
                    c.push_str("/GS1 gs\n");
                }
                c.push_str(&format!("{:.2} {:.2} m\n", tx(poly[0].0), ty(poly[0].1)));
                for p in &poly[1..] {
                    c.push_str(&format!("{:.2} {:.2} l\n", tx(p.0), ty(p.1)));
                }
                c.push_str("h f\n");
                if *style == PenStyle::Highlighter {
                    c.push_str("/GS0 gs\n");
                }
            }
            ElementKind::Shape { kind, a, b, c: c3, color, width } => {
                c.push_str(&format!("{:.3} {:.3} {:.3} RG {:.2} w\n", color[0] as f32 / 255.0, color[1] as f32 / 255.0, color[2] as f32 / 255.0, width * PT));
                match kind {
                    ShapeKind::Line | ShapeKind::Arrow => c.push_str(&format!("{:.2} {:.2} m {:.2} {:.2} l S\n", tx(a.0), ty(a.1), tx(b.0), ty(b.1))),
                    ShapeKind::Rect => c.push_str(&format!("{:.2} {:.2} {:.2} {:.2} re S\n", tx(a.0.min(b.0)), ty(a.1.max(b.1)), (b.0 - a.0).abs() * PT, (b.1 - a.1).abs() * PT)),
                    ShapeKind::Ellipse => {
                        let (cx, cy, rx, ry) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, (b.0 - a.0).abs() / 2.0, (b.1 - a.1).abs() / 2.0);
                        for i in 0..=48 {
                            let t = i as f32 / 48.0 * std::f32::consts::TAU;
                            c.push_str(&format!("{:.2} {:.2} {}\n", tx(cx + rx * t.cos()), ty(cy + ry * t.sin()), if i == 0 { "m" } else { "l" }));
                        }
                        c.push_str("S\n");
                    }
                    ShapeKind::Triangle => {
                        let p3 = c3.unwrap_or(*b);
                        c.push_str(&format!("{:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l h S\n", tx(a.0), ty(a.1), tx(b.0), ty(b.1), tx(p3.0), ty(p3.1)));
                    }
                }
            }
            ElementKind::Text { text, size, color, .. } => {
                c.push_str(&format!("{:.3} {:.3} {:.3} rg\n", color[0] as f32 / 255.0, color[1] as f32 / 255.0, color[2] as f32 / 255.0));
                for (i, line) in text.lines().enumerate() {
                    c.push_str(&format!("BT /F1 {:.1} Tf {:.2} {:.2} Td ({}) Tj ET\n", size * PT, tx(el.x), ty(el.y + size * (i as f32 + 1.0) * 1.2), pdf_text(line)));
                }
            }
            ElementKind::Code { code, output, .. } => {
                c.push_str("0 0 0 rg\n");
                for (i, line) in code.lines().chain(output.lines()).enumerate() {
                    c.push_str(&format!("BT /F2 7 Tf {:.2} {:.2} Td ({}) Tj ET\n", tx(el.x + 12.0), ty(el.y + 30.0 + i as f32 * 20.0), pdf_text(line)));
                }
            }
            ElementKind::Graph { exprs, w, h, xmin, xmax, ymin, ymax, .. } => {
                c.push_str(&format!("0.8 0.8 0.8 RG 0.5 w {:.2} {:.2} {:.2} {:.2} re S\n", tx(el.x), ty(el.y + h), w * PT, h * PT));
                for (pl, col) in graph_polylines(exprs, el, *w, *h, (*xmin, *xmax), (*ymin, *ymax)) {
                    c.push_str(&format!("{:.3} {:.3} {:.3} RG 1.2 w\n", col[0] as f32 / 255.0, col[1] as f32 / 255.0, col[2] as f32 / 255.0));
                    c.push_str(&format!("{:.2} {:.2} m\n", tx(pl[0].0), ty(pl[0].1)));
                    for p in &pl[1..] {
                        c.push_str(&format!("{:.2} {:.2} l\n", tx(p.0), ty(p.1)));
                    }
                    c.push_str("S\n");
                }
                c.push_str("0 0 0 rg\n");
                for (i, g) in exprs.iter().enumerate() {
                    c.push_str(&format!("BT /F1 7 Tf {:.2} {:.2} Td ({}) Tj ET\n", tx(el.x + 8.0), ty(el.y + 18.0 + i as f32 * 18.0), pdf_text(&g.text)));
                }
            }
        }
    }
    c
}

pub fn to_pdf(pages: &[&Page]) -> Vec<u8> {
    let mut objs: Vec<PdfObj> = vec![];
    // 1 catalog, 2 pages, 3 font, 4 mono font, 5 gstate dict
    objs.push(PdfObj("<< /Type /Catalog /Pages 2 0 R >>".into(), None));
    objs.push(PdfObj(String::new(), None)); // filled later
    objs.push(PdfObj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(), None));
    objs.push(PdfObj("<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".into(), None));
    objs.push(PdfObj("<< /GS0 << /Type /ExtGState /ca 1 >> /GS1 << /Type /ExtGState /ca 0.4 >> >>".into(), None));
    let mut kids = vec![];
    for page in pages {
        let h_px = page.content_bottom().max(PAGE_HEIGHT) + 40.0;
        let mut images = vec![];
        let content = page_content(page, h_px, &mut images);
        let mut xobj = String::new();
        for (name, w, h, raw) in images {
            let id = objs.len() + 1;
            objs.push(PdfObj(format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>", raw.len()), Some(raw)));
            xobj.push_str(&format!("/{name} {id} 0 R "));
        }
        let cid = objs.len() + 1;
        let bytes = content.into_bytes();
        objs.push(PdfObj(format!("<< /Length {} >>", bytes.len()), Some(bytes)));
        let pid = objs.len() + 1;
        objs.push(PdfObj(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Contents {cid} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R >> /ExtGState 5 0 R /XObject << {xobj}>> >> >>",
                PAGE_WIDTH * PT,
                h_px * PT
            ),
            None,
        ));
        kids.push(format!("{pid} 0 R"));
    }
    objs[1].0 = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len());
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{}\n", i + 1, o.0).as_bytes());
        if let Some(stream) = &o.1 {
            out.extend_from_slice(b"stream\n");
            out.extend_from_slice(stream);
            out.extend_from_slice(b"\nendstream\n");
        }
        out.extend_from_slice(b"endobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

// ------------------------------- PNG (ink only) -------------------------------

/// Rasterise ink strokes inside `area` to a PNG (black on white): the image of a stroke group
/// sent for recognition (padding 20, max side 2048, area target 72 000 px).
pub const CAPTURE_PADDING: f32 = 20.0;
pub const CAPTURE_MAX_DIMENSION: u32 = 2048;
pub const CAPTURE_TARGET_CANVAS_AREA: f32 = 72_000.0;

pub fn rasterize_ink(strokes: &[Vec<(f32, f32)>], area: &Rect, width: f32) -> Vec<u8> {
    let a = area.expand(CAPTURE_PADDING);
    let scale = (CAPTURE_TARGET_CANVAS_AREA / (a.w * a.h).max(1.0)).sqrt().clamp(0.25, 8.0);
    let (w, h) = (((a.w * scale) as u32).clamp(8, CAPTURE_MAX_DIMENSION), ((a.h * scale) as u32).clamp(8, CAPTURE_MAX_DIMENSION));
    let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
    let r = (width * scale * 0.5).max(1.0);
    for s in strokes {
        for seg in s.windows(2) {
            let (x0, y0) = ((seg[0].0 - a.x) * scale, (seg[0].1 - a.y) * scale);
            let (x1, y1) = ((seg[1].0 - a.x) * scale, (seg[1].1 - a.y) * scale);
            let (minx, maxx) = ((x0.min(x1) - r - 1.0).max(0.0) as u32, ((x0.max(x1) + r + 1.0) as u32).min(w - 1));
            let (miny, maxy) = ((y0.min(y1) - r - 1.0).max(0.0) as u32, ((y0.max(y1) + r + 1.0) as u32).min(h - 1));
            let (dx, dy) = (x1 - x0, y1 - y0);
            let l2 = (dx * dx + dy * dy).max(1e-6);
            for py in miny..=maxy {
                for px in minx..=maxx {
                    let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                    let t = (((fx - x0) * dx + (fy - y0) * dy) / l2).clamp(0.0, 1.0);
                    let d = ((fx - x0 - t * dx).powi(2) + (fy - y0 - t * dy).powi(2)).sqrt();
                    let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let p = img.get_pixel_mut(px, py);
                        let v = (255.0 * (1.0 - cov)) as u8;
                        p.0 = [p.0[0].min(v), p.0[1].min(v), p.0[2].min(v)];
                    }
                }
            }
        }
    }
    let mut out = vec![];
    let _ = image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}
