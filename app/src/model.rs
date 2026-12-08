//! Notebook data model: bookshelves > notebooks (units) > sections > pages > elements.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const PAGE_WIDTH: f32 = 1080.0; // PAGE_WIDTH, chunk 2hc4s65drkvww
pub const PAGE_HEIGHT: f32 = 1440.0; // PAGE_HEIGHT
pub const PAGE_GAP: f32 = 24.0; // PAGE_GAP
pub const RULED_SPACING: f32 = 36.0; // RULED_DEFAULT_SPACING
pub const RULED_MARGIN_X: f32 = 103.0; // RULED_MARGIN_X_DEFAULT
pub const GRID_SPACING: f32 = 36.0; // GRID_DEFAULT_SPACING
pub const DOT_RADIUS: f32 = 1.5; // PATTERN_DOT_RADIUS
pub const MAX_POINTS_PER_STROKE: usize = 50_000; // MAX_POINTS_PER_STROKE
pub const MAX_HISTORY_SIZE: usize = 100; // MAX_HISTORY_SIZE

static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn new_id() -> u64 {
    let t = now_ms() as u64;
    let n = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    (t << 12) ^ n
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
    pub p: f32,
    pub t: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum PenStyle {
    Pen,
    Pencil,
    Fountain,
    Highlighter,
}

impl PenStyle {
    pub fn label(&self) -> &'static str {
        match self {
            PenStyle::Pen => "Pen",
            PenStyle::Pencil => "Pencil",
            PenStyle::Fountain => "Fountain pen",
            PenStyle::Highlighter => "Highlighter",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ShapeKind {
    Line,
    Arrow,
    Rect,
    Ellipse,
    Triangle,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect { x, y, w: self.right().max(o.right()) - x, h: self.bottom().max(o.bottom()) - y }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
    pub fn expand(&self, m: f32) -> Rect {
        Rect { x: self.x - m, y: self.y - m, w: self.w + 2.0 * m, h: self.h + 2.0 * m }
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && self.right() > o.x && self.y < o.bottom() && self.bottom() > o.y
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GraphExpr {
    pub text: String,
    pub color: [u8; 3],
    pub visible: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GraphTable {
    pub rows: Vec<Vec<String>>, // each row: x, y (, z)
    pub model: String,          // regression model id ("auto", "linear", ...)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ElementKind {
    Stroke { pts: Vec<Pt>, style: PenStyle, color: [u8; 4], width: f32 },
    Shape { kind: ShapeKind, a: (f32, f32), b: (f32, f32), c: Option<(f32, f32)>, color: [u8; 4], width: f32 },
    Text { text: String, size: f32, color: [u8; 4], width: f32 },
    Graph { exprs: Vec<GraphExpr>, tables: Vec<GraphTable>, w: f32, h: f32, three_d: bool, yaw: f32, pitch: f32, xmin: f64, xmax: f64, ymin: f64, ymax: f64 },
    Code { code: String, lang: String, w: f32, output: String },
    Image { png_b64: String, w: f32, h: f32, px_w: u32, px_h: u32, pdf_page: bool },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Element {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub kind: ElementKind,
    pub created: f64,
    pub modified: f64,
}

impl Element {
    pub fn new(x: f32, y: f32, kind: ElementKind) -> Self {
        let t = now_ms();
        Element { id: new_id(), x, y, kind, created: t, modified: t }
    }

    pub fn bounds(&self) -> Rect {
        match &self.kind {
            ElementKind::Stroke { pts, width, .. } => {
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for p in pts {
                    x0 = x0.min(p.x);
                    y0 = y0.min(p.y);
                    x1 = x1.max(p.x);
                    y1 = y1.max(p.y);
                }
                if pts.is_empty() {
                    return Rect { x: self.x, y: self.y, w: 0.0, h: 0.0 };
                }
                let m = width * 0.5;
                Rect { x: x0 - m, y: y0 - m, w: x1 - x0 + 2.0 * m, h: y1 - y0 + 2.0 * m }
            }
            ElementKind::Shape { a, b, c, width, .. } => {
                let mut xs = vec![a.0, b.0];
                let mut ys = vec![a.1, b.1];
                if let Some(c) = c {
                    xs.push(c.0);
                    ys.push(c.1);
                }
                let x0 = xs.iter().cloned().fold(f32::MAX, f32::min);
                let x1 = xs.iter().cloned().fold(f32::MIN, f32::max);
                let y0 = ys.iter().cloned().fold(f32::MAX, f32::min);
                let y1 = ys.iter().cloned().fold(f32::MIN, f32::max);
                Rect { x: x0 - width, y: y0 - width, w: x1 - x0 + 2.0 * width, h: y1 - y0 + 2.0 * width }
            }
            ElementKind::Text { text, size, width, .. } => {
                let lines = text.lines().count().max(1) as f32;
                Rect { x: self.x, y: self.y, w: *width, h: lines * size * 1.35 + 8.0 }
            }
            ElementKind::Graph { w, h, .. } => Rect { x: self.x, y: self.y, w: *w, h: *h },
            ElementKind::Code { code, w, output, .. } => {
                let n = code.lines().count().max(1) + output.lines().count() + 3;
                Rect { x: self.x, y: self.y, w: *w, h: n as f32 * 20.0 + 40.0 }
            }
            ElementKind::Image { w, h, .. } => Rect { x: self.x, y: self.y, w: *w, h: *h },
        }
    }

    pub fn is_ink(&self) -> bool {
        matches!(&self.kind, ElementKind::Stroke { style, .. } if *style != PenStyle::Highlighter)
            || matches!(&self.kind, ElementKind::Shape { kind: ShapeKind::Line, .. })
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        self.x += dx;
        self.y += dy;
        match &mut self.kind {
            ElementKind::Stroke { pts, .. } => {
                for p in pts {
                    p.x += dx;
                    p.y += dy;
                }
            }
            ElementKind::Shape { a, b, c, .. } => {
                a.0 += dx;
                a.1 += dy;
                b.0 += dx;
                b.1 += dy;
                if let Some(c) = c {
                    c.0 += dx;
                    c.1 += dy;
                }
            }
            _ => {}
        }
        self.modified = now_ms();
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Paper {
    Ruled,
    Grid,
    Dotted,
    Blank,
    RuledNoMargin,
    GridUniform,
}

impl Paper {
    /// Settings order and labels (`SETTINGS_PAPER_ORDER` / `SETTINGS_PAPER_LABELS`, web module 363748).
    pub const SETTINGS_ORDER: [Paper; 6] = [Paper::Ruled, Paper::RuledNoMargin, Paper::Grid, Paper::GridUniform, Paper::Dotted, Paper::Blank];
    pub fn label(&self) -> &'static str {
        match self {
            Paper::Ruled => "Ruled (margin)",
            Paper::RuledNoMargin => "Ruled",
            Paper::Grid => "Grid",
            Paper::GridUniform => "Grid (uniform)",
            Paper::Dotted => "Dotted",
            Paper::Blank => "Blank",
        }
    }
}

/// Tutor verdict for one stroke group (line of working): description, latex, correct
/// (null = incomplete), domain, error_nature, hint.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Verdict {
    pub group_key: String,
    pub element_ids: Vec<u64>,
    pub bounds: Rect,
    pub text: String,
    pub latex: String,
    pub correct: Option<bool>,
    pub domain: String,
    pub error_nature: Option<String>,
    pub code: String,
    pub hint: Option<String>,
    pub explanation: Option<String>,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Page {
    pub id: u64,
    pub title: String,
    pub auto_title: bool,
    pub paper: Paper,
    pub elements: Vec<Element>,
    #[serde(default)]
    pub verdicts: Vec<Verdict>,
    #[serde(default)]
    pub recognized: HashMap<String, String>, // group key -> recognized text (for search)
    pub created: f64,
    pub modified: f64,
    #[serde(default)]
    pub study_ms: f64,
    #[serde(default)]
    pub trashed: bool,
    #[serde(default)]
    pub trashed_at: f64,
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub opened: f64,
}

impl Page {
    pub fn new(title: &str) -> Self {
        let t = now_ms();
        Page {
            id: new_id(),
            title: title.to_string(),
            auto_title: true,
            paper: Paper::Ruled,
            elements: vec![],
            verdicts: vec![],
            recognized: HashMap::new(),
            created: t,
            modified: t,
            study_ms: 0.0,
            trashed: false,
            trashed_at: 0.0,
            starred: false,
            opened: 0.0,
        }
    }

    /// Searchable text: title, typed text, code, graph expressions and recognized handwriting.
    pub fn text_content(&self) -> String {
        let mut s = String::new();
        s.push_str(&self.title);
        s.push('\n');
        for e in &self.elements {
            match &e.kind {
                ElementKind::Text { text, .. } => {
                    s.push_str(text);
                    s.push('\n');
                }
                ElementKind::Code { code, .. } => {
                    s.push_str(code);
                    s.push('\n');
                }
                ElementKind::Graph { exprs, .. } => {
                    for x in exprs {
                        s.push_str(&x.text);
                        s.push('\n');
                    }
                }
                _ => {}
            }
        }
        let mut keys: Vec<_> = self.recognized.keys().collect();
        keys.sort();
        for k in keys {
            s.push_str(&self.recognized[k]);
            s.push('\n');
        }
        s
    }

    pub fn content_bottom(&self) -> f32 {
        self.elements.iter().map(|e| e.bounds().bottom()).fold(0.0, f32::max)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub id: u64,
    pub title: String,
    pub pages: Vec<Page>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Notebook {
    pub id: u64,
    pub title: String,
    pub color: [u8; 3],
    pub sections: Vec<Section>,
    #[serde(default)]
    pub trashed: bool,
    #[serde(default)]
    pub trashed_at: f64,
    #[serde(default)]
    pub opened: f64,
}

impl Notebook {
    pub fn new(title: &str, color: [u8; 3], sections: Vec<Section>) -> Self {
        Notebook { id: new_id(), title: title.into(), color, sections, trashed: false, trashed_at: 0.0, opened: now_ms() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Shelf {
    pub id: u64,
    pub title: String,
    pub notebooks: Vec<Notebook>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Library {
    pub shelves: Vec<Shelf>,
    #[serde(default)]
    pub templates: Vec<crate::recognize::Template>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub mistakes: Vec<MistakeLog>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MistakeLog {
    pub at: f64,
    pub page_id: u64,
    pub domain: String,
    pub code: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tutor_enabled: bool,
    pub tutor_underline_errors: bool,
    pub tutor_show_checking: bool,
    pub stroke_stabilization: f32,
    pub pen_width: f32,
    pub dark: bool,
    pub claude_key: String,
    pub claude_model: String,
    pub use_ai: bool,
    pub page_mode: bool,
    pub theme: String,
    pub handedness: String,
    pub trash_keep_days: u32,
    pub ai_provider: String,
    pub palm_rejection: bool,
    pub pinch_zoom: bool,
    pub finger_draws: bool,
    pub scribble_erase: bool,
    pub hold_to_ask: bool,
    pub double_tap_ask: bool,
    pub snap_grid: bool,
    pub align_text: bool,
    pub invert_images: bool,
    pub shape_snap: bool,
    pub upper_button: String,
    pub lower_button: String,
    pub recent_cleared_at: f64,
    pub page_aspect: String,
    pub page_orientation: String,
    pub default_background: Paper,
    pub scribble_sensitivity: String,
    pub scroll_behavior: String,
    pub conversion_enabled: bool,
    pub correctness_mode: bool,
    pub codex_model: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            tutor_enabled: true,
            tutor_underline_errors: true,
            tutor_show_checking: false,
            stroke_stabilization: 35.0,
            pen_width: 2.7,
            dark: true,
            claude_key: String::new(),
            claude_model: "claude-sonnet-5-5".into(),
            use_ai: false,
            page_mode: false,
            theme: "dark".into(),
            handedness: "Right".into(),
            trash_keep_days: 30,
            ai_provider: "claude_code".into(),
            palm_rejection: true,
            pinch_zoom: true,
            finger_draws: false,
            scribble_erase: true,
            hold_to_ask: true,
            double_tap_ask: true,
            snap_grid: false,
            align_text: true,
            invert_images: false,
            shape_snap: true,
            upper_button: "eraser".into(),
            lower_button: "eraser".into(),
            recent_cleared_at: 0.0,
            page_aspect: "a4".into(),
            page_orientation: "portrait".into(),
            default_background: Paper::Ruled,
            scribble_sensitivity: "standard".into(),
            scroll_behavior: "pan".into(),
            conversion_enabled: true,
            correctness_mode: false,
            codex_model: crate::codex_cli::DEFAULT_MODEL.into(),
        }
    }
}

impl Settings {
    /// Bring settings saved by older versions onto the current value names.
    pub fn normalize(&mut self) {
        self.theme = match self.theme.to_lowercase().as_str() {
            "light" => "light",
            "sepia" => "sepia",
            "high-contrast" | "high contrast" => "high-contrast",
            _ => "dark",
        }
        .into();
        for b in [&mut self.upper_button, &mut self.lower_button] {
            let v = b.to_lowercase();
            *b = match v.as_str() {
                "eraser" | "cursor" | "lasso" | "pan" => v,
                "highlighter" => "eraser".into(),
                _ => "none".into(),
            };
        }
        if ![ "less", "standard", "more" ].contains(&self.scribble_sensitivity.as_str()) {
            self.scribble_sensitivity = "standard".into();
        }
        if self.scroll_behavior != "zoom" {
            self.scroll_behavior = "pan".into();
        }
        self.dark = self.is_dark();
        self.tutor_enabled = self.tutor_underline_errors || self.correctness_mode || self.tutor_show_checking;
    }

    pub fn is_dark(&self) -> bool {
        matches!(self.theme.as_str(), "dark" | "high-contrast")
    }

    /// Height / width of a fixed paper sheet (A4, US Letter, 16:9, 4:3, square; portrait or landscape).
    pub fn sheet_ratio(&self) -> f32 {
        let r = match self.page_aspect.as_str() {
            "letter" => 11.0 / 8.5,
            "16:9" => 16.0 / 9.0,
            "4:3" => 4.0 / 3.0,
            "square" => 1.0,
            _ => 297.0 / 210.0,
        };
        if self.page_orientation == "landscape" && self.page_aspect != "square" { 1.0 / r } else { r }
    }
}

pub fn ink_color(c: [u8; 4]) -> eframe::egui::Color32 {
    eframe::egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

impl Library {
    pub fn sample() -> Self {
        let mut lib = Library { shelves: vec![], templates: vec![], settings: Settings::default(), mistakes: vec![] };
        let mut maths = Notebook::new("Getting Started", [80, 96, 80], vec![]);
        let mut calc = Section { id: new_id(), title: "Calculus".into(), pages: vec![] };
        let mut p = Page::new("Derivatives");
        p.auto_title = false;
        let add_text = |p: &mut Page, x: f32, y: f32, s: &str, size: f32, color: [u8; 4]| {
            p.elements.push(Element::new(x, y, ElementKind::Text { text: s.into(), size, color, width: 820.0 }));
        };
        add_text(&mut p, 150.0, 70.0, "Derivatives", 54.0, [30, 30, 30, 255]);
        add_text(&mut p, 150.0, 160.0, "A derivative is the slope at a point.", 26.0, [90, 90, 90, 255]);
        add_text(&mut p, 150.0, 232.0, "01 / Slope at a point", 28.0, [70, 100, 70, 255]);
        add_text(&mut p, 150.0, 290.0, "f(x) = x^2  ->  f'(x) = 2x", 32.0, [30, 30, 30, 255]);
        p.elements.push(Element::new(
            150.0,
            350.0,
            ElementKind::Graph {
                exprs: vec![
                    GraphExpr { text: "y = x^2".into(), color: [70, 110, 170], visible: true },
                    GraphExpr { text: "y = 4x - 4".into(), color: [86, 112, 90], visible: true },
                ],
                tables: vec![],
                w: 520.0,
                h: 360.0,
                three_d: false,
                yaw: 0.6,
                pitch: 0.5,
                xmin: -3.0,
                xmax: 4.0,
                ymin: -2.0,
                ymax: 10.0,
            },
        ));
        add_text(&mut p, 150.0, 760.0, "02 / The power rule", 28.0, [70, 100, 70, 255]);
        add_text(&mut p, 150.0, 812.0, "d/dx (x^n) = n x^(n-1)", 32.0, [30, 30, 30, 255]);
        add_text(&mut p, 150.0, 870.0, "Bring the power down. Reduce it by one.", 24.0, [90, 90, 90, 255]);
        calc.pages.push(p);

        let mut q = Page::new("Rectangle perimeter");
        q.auto_title = false;
        add_text(&mut q, 130.0, 90.0, "6  A rectangle has perimeter 26 cm.\n    Find the value of x.", 30.0, [20, 20, 20, 255]);
        q.elements.push(Element::new(
            0.0,
            0.0,
            ElementKind::Shape { kind: ShapeKind::Rect, a: (300.0, 250.0), b: (560.0, 360.0), c: None, color: [30, 30, 30, 255], width: 2.0 },
        ));
        add_text(&mut q, 360.0, 205.0, "(x + 3) cm", 24.0, [20, 20, 20, 255]);
        add_text(&mut q, 575.0, 290.0, "x cm", 24.0, [20, 20, 20, 255]);
        calc.pages.push(q);

        let mut r = Page::new("Radial waves");
        r.auto_title = false;
        add_text(&mut r, 150.0, 80.0, "Radial waves", 48.0, [60, 90, 70, 255]);
        add_text(&mut r, 150.0, 150.0, "One height for every distance.", 24.0, [90, 90, 90, 255]);
        r.elements.push(Element::new(
            150.0,
            220.0,
            ElementKind::Graph {
                exprs: vec![GraphExpr { text: "z = sin(x^2 + y^2)".into(), color: [70, 110, 170], visible: true }],
                tables: vec![],
                w: 560.0,
                h: 420.0,
                three_d: true,
                yaw: 0.7,
                pitch: 0.55,
                xmin: -3.0,
                xmax: 3.0,
                ymin: -3.0,
                ymax: 3.0,
            },
        ));
        calc.pages.push(r);
        maths.sections.push(calc);
        let mut alg = Section { id: new_id(), title: "Algebra".into(), pages: vec![] };
        let mut a = Page::new("Linear equations");
        a.auto_title = false;
        add_text(&mut a, 150.0, 80.0, "Solving linear equations", 40.0, [30, 30, 30, 255]);
        add_text(&mut a, 150.0, 150.0, "Do the same to both sides. Moving a term across = flips its sign.", 24.0, [90, 90, 90, 255]);
        alg.pages.push(a);
        maths.sections.push(alg);
        let physics = Notebook::new("Physics", [70, 96, 130], vec![Section { id: new_id(), title: "Motion".into(), pages: vec![Page::new("Untitled page")] }]);
        lib.shelves.push(Shelf { id: new_id(), title: "My shelf".into(), notebooks: vec![maths, physics] });
        lib
    }

    pub fn all_pages(&self) -> Vec<(usize, usize, usize, usize)> {
        let mut v = vec![];
        for (si, s) in self.shelves.iter().enumerate() {
            for (ni, n) in s.notebooks.iter().enumerate() {
                if n.trashed {
                    continue;
                }
                for (ci, c) in n.sections.iter().enumerate() {
                    for (pi, p) in c.pages.iter().enumerate() {
                        if !p.trashed {
                            v.push((si, ni, ci, pi));
                        }
                    }
                }
            }
        }
        v
    }

    pub fn page(&self, k: (usize, usize, usize, usize)) -> Option<&Page> {
        self.shelves.get(k.0)?.notebooks.get(k.1)?.sections.get(k.2)?.pages.get(k.3)
    }

    pub fn page_mut(&mut self, k: (usize, usize, usize, usize)) -> Option<&mut Page> {
        self.shelves.get_mut(k.0)?.notebooks.get_mut(k.1)?.sections.get_mut(k.2)?.pages.get_mut(k.3)
    }

    pub fn find_page(&self, id: u64) -> Option<(usize, usize, usize, usize)> {
        self.all_pages().into_iter().find(|k| self.page(*k).map(|p| p.id) == Some(id))
    }

    /// `~/Library/Application Support/OpenDerive/library.json`, or `$OPENDERIVE_DATA_DIR/library.json`
    /// when that is set (demos, tests). The first time, notes saved under the app's earlier names
    /// (Geist, then DeriveRebuild) are copied over; the old files are left where they were.
    pub fn store_path() -> std::path::PathBuf {
        if let Some(dir) = std::env::var_os("OPENDERIVE_DATA_DIR").filter(|d| !d.is_empty()) {
            return std::path::Path::new(&dir).join("library.json");
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let support = std::path::Path::new(&home).join("Library/Application Support");
        let p = support.join("OpenDerive/library.json");
        if !p.exists() {
            if let Some(old) = ["Geist", "DeriveRebuild"].iter().map(|n| support.join(n).join("library.json")).find(|o| o.exists()) {
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                if std::fs::copy(&old, &p).is_ok() {
                    eprintln!("OpenDerive: copied your notes from {}", old.display());
                }
            }
        }
        p
    }

    pub fn load() -> Self {
        let p = Self::store_path();
        if let Ok(s) = std::fs::read_to_string(&p) {
            if let Ok(l) = serde_json::from_str::<Library>(&s) {
                return l;
            }
        }
        Self::sample()
    }

    pub fn save(&self) {
        let _ = self.save_checked();
    }

    /// Write the library atomically (temp file, then rename) and say whether it worked.
    pub fn save_checked(&self) -> Result<(), String> {
        let p = Self::store_path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let s = serde_json::to_string(self).map_err(|e| e.to_string())?;
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, s).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
    }
}

/// `OPENDERIVE_<name>`, falling back to the app's earlier `GEIST_<name>` spelling.
pub fn env_var(name: &str) -> Option<String> {
    ["OPENDERIVE_", "GEIST_"].iter().find_map(|p| std::env::var(format!("{p}{name}")).ok().filter(|v| !v.is_empty()))
}
