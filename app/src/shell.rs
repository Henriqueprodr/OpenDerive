//! OpenDerive's shell: a left navigation sidebar (Home, Library, Recent, Graph, Trash,
//! Settings), full-page views for each, the Settings dialog, and the editor's top bar,
//! notebook pane and floating tool palette.

use crate::app::*;
use crate::model::*;
use crate::search;
use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Home,
    Library,
    Recent,
    Graph,
    Trash,
    Editor,
}

pub const SETTINGS_SECTIONS: [(&str, &str, &str); 10] = [
    ("", "General", "list"),
    ("APPEARANCE", "Theme", "theme"),
    ("", "Paper & layout", "paper"),
    ("WRITING", "Pen & stylus", "pen"),
    ("", "Gestures & touch", "hand"),
    ("INTELLIGENCE", "Tutor & recognition", "tutor"),
    ("SYSTEM", "Keyboard shortcuts", "keyboard"),
    ("", "Account", "person"),
    ("", "Connections", "plug"),
    ("", "About", "info"),
];

pub struct GraphState {
    pub pan: Vec2,
    pub zoom: f32,
    pub book: Option<u64>,
    pub structure: bool,
    pub similar: bool,
    pub topic: bool,
    pub cutoff: f32,
    pub colour_by_type: bool,
    pub find: String,
    pub options_open: bool,
    pub cache_key: u64,
    pub layout: Vec<(f32, f32)>,
}

impl Default for GraphState {
    fn default() -> Self {
        GraphState { pan: Vec2::ZERO, zoom: 1.0, book: None, structure: true, similar: true, topic: true, cutoff: 0.35, colour_by_type: false, find: String::new(), options_open: true, cache_key: 0, layout: vec![] }
    }
}

// ------------------------------------------------------------------ palette & fonts

pub struct Pal {
    pub bg: Color32,
    pub side: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub card: Color32,
    pub card_hi: Color32,
    pub card_line: Color32,
    pub input: Color32,
    pub input_line: Color32,
    pub sel: Color32,
    pub red: Color32,
    pub node: Color32,
    pub modal: Color32,
    pub modal_side: Color32,
    /// canvas: page, ruling, margin / strong rule, desk around a sheet, sheet edge, default ink
    pub page: Color32,
    pub rule: Color32,
    pub margin: Color32,
    pub desk: Color32,
    pub edge: Color32,
    pub ink: Color32,
}

fn hex(s: &str) -> Color32 {
    let s = s.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0);
    if s.len() == 8 { Color32::from_rgba_unmultiplied(v(0), v(2), v(4), v(6)) } else { Color32::from_rgb(v(0), v(2), v(4)) }
}

fn over(top: Color32, alpha: f32, base: Color32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 * alpha + b as f32 * (1.0 - alpha)).round() as u8;
    Color32::from_rgb(m(top.r(), base.r()), m(top.g(), base.g()), m(top.b(), base.b()))
}

/// The four themes, and the swatches in Settings → Theme (paper, ink, rule, accent, desk, edge
/// per theme).
pub fn pal_for(theme: &str) -> Pal {
    // app-bg, sidebar, surface-1, surface-2, border, border-strong, text-primary, text-secondary,
    // text-muted, primary, on-primary, danger, canvas-page, canvas-rule, canvas-rule-strong,
    // canvas-paper (desk), sheet edge, ink
    let t: [&str; 18] = match theme {
        "light" => ["#fafbfc", "#f8f9fb", "#ffffff", "#f4f5f7", "#e5e7eb", "#928d81", "#1a1d23", "#585346", "#757064", "#4a5d4e", "#ffffff", "#ef4444", "#ffffff", "#e5e5e5", "#ffcccc", "#f3f4f6", "#cfd1d5", "#1a1d23"],
        "sepia" => ["#f1e7cf", "#ebe0c6", "#faf5e8", "#f0e6cf", "#cdba98", "#98806b", "#4a3526", "#6e5440", "#79634f", "#5c6b4a", "#fffaf3", "#a8392c", "#faf3df", "#dccba4", "#a8480a", "#e3d3b0", "#c1b092", "#4a3526"],
        "high-contrast" => ["#08090b", "#0f1014", "#161820", "#20232b", "#6b6f78", "#6a6f7a", "#eceef1", "#c9cdd6", "#a3a8b4", "#9bc1a4", "#08090b", "#f87171", "#0f1015", "#62656e", "#9bc1a4", "#050608", "#6b6f78", "#eceef1"],
        _ => ["#121215", "#161619", "#1c1c20", "#242428", "#2e2e33", "#716d65", "#fafafa", "#b2afa6", "#8e8b82", "#6b8e73", "#121215", "#fd5c51", "#0f131a", "#ffffff26", "#fd5c5140", "#0a0b0e", "#222326", "#fafafa"],
    };
    let side = hex(t[1]);
    let primary = hex(t[9]);
    let page = hex(t[12]);
    let flat = |c: Color32| if c.a() < 255 { over(Color32::from_rgb(c.r(), c.g(), c.b()), c.a() as f32 / 255.0, page) } else { c };
    Pal {
        bg: hex(t[0]),
        side,
        line: hex(t[4]),
        text: hex(t[6]),
        muted: hex(t[7]),
        faint: hex(t[8]),
        accent: primary,
        accent_text: hex(t[10]),
        card: hex(t[2]),
        card_hi: hex(t[3]),
        card_line: hex(t[4]),
        input: hex(t[2]),
        input_line: hex(t[5]),
        sel: over(primary, 0.15, side),
        red: hex(t[11]),
        node: primary,
        modal: hex(t[2]),
        modal_side: side,
        page,
        rule: flat(hex(t[13])),
        margin: flat(hex(t[14])),
        desk: hex(t[15]),
        edge: hex(t[16]),
        ink: hex(t[17]),
    }
}

pub fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("serif".into()))
}

pub fn sans(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Type scale in points. Headings use STIX Two Text at weight 500.
pub const TEXT_XS: f32 = 13.0;
pub const TEXT_SM: f32 = 15.0;
pub const TEXT_BASE: f32 = 17.0;
pub const TEXT_LG: f32 = 18.0;
pub const TEXT_XL: f32 = 20.0;
pub const TEXT_2XL: f32 = 24.0;
pub const TEXT_3XL: f32 = 30.0;

/// IBM Plex Sans Medium (weight 500).
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

/// IBM Plex Sans SemiBold (weight 600, used for labels, titles and buttons).
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Interface text in IBM Plex Sans, headings in STIX Two Text (weight 500). Both are SIL Open
/// Font License fonts, carried inside the program (assets/fonts, with their licences). SF and
/// the default egui fonts stay behind them for symbols they lack.
pub fn install_fonts(ctx: &egui::Context) {
    use std::sync::Arc;
    let mut defs = egui::FontDefinitions::default();
    let embedded: [(&str, &[u8]); 6] = [
        ("plex400", include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf")),
        ("plex500", include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf")),
        ("plex600", include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf")),
        ("stix400", include_bytes!("../assets/fonts/STIXTwoText-400.ttf")),
        ("stix500", include_bytes!("../assets/fonts/STIXTwoText-500.ttf")),
        ("stix600", include_bytes!("../assets/fonts/STIXTwoText-600.ttf")),
    ];
    for (name, bytes) in embedded {
        defs.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    // fallbacks for characters outside Plex's Latin sets (arrows, maths symbols, emoji…)
    let mut fallback: Vec<String> = vec![];
    if let Ok(sf) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
        defs.font_data.insert("sf".into(), Arc::new(egui::FontData::from_owned(sf)));
        fallback.push("sf".into());
    }
    fallback.extend(defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    let chain = |first: &[&str]| -> Vec<String> { first.iter().map(|s| s.to_string()).chain(fallback.iter().cloned()).collect() };
    defs.families.insert(FontFamily::Proportional, chain(&["plex400"]));
    defs.families.insert(FontFamily::Name("medium".into()), chain(&["plex500"]));
    defs.families.insert(FontFamily::Name("semibold".into()), chain(&["plex600"]));
    defs.families.insert(FontFamily::Name("serif".into()), chain(&["stix500"]));
    defs.families.insert(FontFamily::Name("serif-regular".into()), chain(&["stix400"]));
    ctx.set_fonts(defs);
}

pub fn ago(t: f64) -> String {
    let s = ((now_ms() - t) / 1000.0).max(0.0);
    if s < 60.0 {
        "just now".into()
    } else if s < 3600.0 {
        format!("{}m ago", (s / 60.0) as u64)
    } else if s < 86400.0 {
        format!("{}h ago", (s / 3600.0) as u64)
    } else {
        format!("{}d ago", (s / 86400.0) as u64)
    }
}

// ------------------------------------------------------------------ line icons

pub fn line_icon(p: &egui::Painter, kind: &str, c: Pos2, size: f32, col: Color32) {
    let k = size / 20.0;
    let st = Stroke::new(1.6 * k.max(0.8), col);
    let v = |x: f32, y: f32| c + vec2(x * k, y * k);
    let seg = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([v(a.0, a.1), v(b.0, b.1)], st);
    };
    let poly = |pts: &[(f32, f32)]| {
        p.line(pts.iter().map(|q| v(q.0, q.1)).collect(), st);
    };
    let arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32| {
        let n = 24;
        p.line(
            (0..=n)
                .map(|i| {
                    let a = a0 + (a1 - a0) * i as f32 / n as f32;
                    v(cx + r * a.cos(), cy + r * a.sin())
                })
                .collect(),
            st,
        );
    };
    let tau = std::f32::consts::TAU;
    match kind {
        "home" => {
            poly(&[(-8.0, -1.0), (0.0, -8.0), (8.0, -1.0)]);
            poly(&[(-6.0, -3.0), (-6.0, 8.0), (6.0, 8.0), (6.0, -3.0)]);
            poly(&[(-2.0, 8.0), (-2.0, 3.0), (2.0, 3.0), (2.0, 8.0)]);
        }
        "library" => {
            poly(&[(0.0, -5.0), (-3.0, -7.0), (-9.0, -7.0), (-9.0, 7.0), (-3.0, 7.0), (0.0, 8.5), (3.0, 7.0), (9.0, 7.0), (9.0, -7.0), (3.0, -7.0), (0.0, -5.0), (0.0, 8.5)]);
        }
        "recent" => {
            arc(0.0, 0.0, 8.5, 0.0, tau);
            poly(&[(0.0, -5.0), (0.0, 0.0), (4.0, 2.5)]);
        }
        "graph" => {
            for (a, b) in [((-6.0, -6.0), (0.0, 0.0)), ((6.0, -6.0), (0.0, 0.0)), ((0.0, 0.0), (-6.0, 7.0)), ((0.0, 0.0), (7.0, 6.0))] {
                seg(a, b);
            }
            for q in [(-6.0, -6.0), (6.0, -6.0), (-6.0, 7.0), (7.0, 6.0)] {
                p.circle_filled(v(q.0, q.1), 2.6 * k, col);
            }
            p.circle_stroke(v(0.0, 0.0), 2.4 * k, st);
        }
        "trash" => {
            seg((-8.0, -5.0), (8.0, -5.0));
            poly(&[(-3.0, -5.0), (-3.0, -8.0), (3.0, -8.0), (3.0, -5.0)]);
            poly(&[(-6.0, -5.0), (-5.0, 8.0), (5.0, 8.0), (6.0, -5.0)]);
            seg((-2.0, -1.0), (-2.0, 5.0));
            seg((2.0, -1.0), (2.0, 5.0));
        }
        "settings" => {
            arc(0.0, 0.0, 3.0, 0.0, tau);
            let pts: Vec<Pos2> = (0..=48)
                .map(|i| {
                    let a = i as f32 / 48.0 * tau;
                    let r = if (i / 3) % 2 == 0 { 8.5 } else { 6.5 };
                    v(r * a.cos(), r * a.sin())
                })
                .collect();
            p.line(pts, st);
        }
        "plus" => {
            seg((-7.0, 0.0), (7.0, 0.0));
            seg((0.0, -7.0), (0.0, 7.0));
        }
        "minus" => seg((-7.0, 0.0), (7.0, 0.0)),
        "plug" => {
            p.rect_stroke(Rect::from_center_size(v(0.0, -1.0), vec2(12.0 * k, 9.0 * k)), 2.0, st, StrokeKind::Middle);
            seg((-3.0, -5.5), (-3.0, -9.0));
            seg((3.0, -5.5), (3.0, -9.0));
            seg((0.0, 3.5), (0.0, 8.5));
        }
        "search" => {
            arc(-2.0, -2.0, 6.0, 0.0, tau);
            seg((2.5, 2.5), (8.0, 8.0));
        }
        "star" | "star_filled" => {
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let r = if i % 2 == 0 { 8.0 } else { 3.6 };
                    v(r * a.cos(), r * a.sin())
                })
                .collect();
            if kind == "star_filled" {
                for i in 0..10 {
                    p.add(egui::Shape::convex_polygon(vec![v(0.0, 0.0), pts[i], pts[(i + 1) % 10]], col, Stroke::NONE));
                }
            } else {
                p.add(egui::Shape::closed_line(pts, st));
            }
        }
        "dots" => {
            for i in -1..=1 {
                p.circle_filled(v(i as f32 * 5.0, 0.0), 1.4 * k.max(0.8), col);
            }
        }
        "vdots" => {
            for i in -1..=1 {
                p.circle_filled(v(0.0, i as f32 * 4.5), 1.3 * k.max(0.8), col);
            }
        }
        "chevron_down" => poly(&[(-5.0, -2.5), (0.0, 2.5), (5.0, -2.5)]),
        "chevron_up" => poly(&[(-5.0, 2.5), (0.0, -2.5), (5.0, 2.5)]),
        "collapse" => {
            poly(&[(-1.0, -6.0), (-7.0, 0.0), (-1.0, 6.0)]);
            poly(&[(6.0, -6.0), (0.0, 0.0), (6.0, 6.0)]);
        }
        "page" => {
            poly(&[(-6.0, -8.0), (2.0, -8.0), (6.0, -4.0), (6.0, 8.0), (-6.0, 8.0), (-6.0, -8.0)]);
            poly(&[(2.0, -8.0), (2.0, -4.0), (6.0, -4.0)]);
            seg((-3.0, 0.0), (3.0, 0.0));
            seg((-3.0, 3.5), (3.0, 3.5));
        }
        "book" => {
            p.rect_stroke(Rect::from_min_max(v(-7.0, -8.0), v(-1.0, 8.0)), 1.0, st, StrokeKind::Middle);
            p.rect_stroke(Rect::from_min_max(v(-1.0, -8.0), v(6.0, 8.0)), 1.0, st, StrokeKind::Middle);
            seg((1.0, -4.0), (4.0, -4.0));
        }
        "close" => {
            seg((-6.0, -6.0), (6.0, 6.0));
            seg((-6.0, 6.0), (6.0, -6.0));
        }
        "check" => poly(&[(-5.0, 0.0), (-1.5, 3.5), (5.5, -4.0)]),
        "undo" | "redo" => {
            let s = if kind == "undo" { -1.0 } else { 1.0 };
            let pts: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let a = -2.4 + i as f32 / 16.0 * 4.3;
                    (-s * 6.5 * a.cos(), 1.0 + 6.5 * a.sin())
                })
                .collect();
            let st0 = pts[0];
            poly(&pts);
            poly(&[(st0.0 - s * 0.5, st0.1 - 5.0), st0, (st0.0 + s * 5.0, st0.1 - 1.0)]);
        }
        "pages" => {
            p.rect_stroke(Rect::from_min_max(v(-8.0, -4.0), v(5.0, 7.0)), 1.5, st, StrokeKind::Middle);
            poly(&[(-5.0, -4.0), (-5.0, -7.0), (8.0, -7.0), (8.0, 4.0), (5.0, 4.0)]);
            seg((-8.0, -1.0), (5.0, -1.0));
        }
        "text" => {
            seg((-6.0, -7.0), (6.0, -7.0));
            seg((0.0, -7.0), (0.0, 8.0));
        }
        "pen" => {
            poly(&[(-7.0, 7.0), (-6.0, 3.0), (3.5, -6.5), (6.5, -3.5), (-3.0, 6.0), (-7.0, 7.0)]);
            seg((1.5, -4.5), (4.5, -1.5));
        }
        "fountain" => {
            poly(&[(0.0, -8.0), (6.0, -1.0), (2.0, 6.0), (-2.0, 6.0), (-6.0, -1.0), (0.0, -8.0)]);
            seg((0.0, -8.0), (0.0, 0.0));
            p.circle_stroke(v(0.0, 1.5), 1.4 * k, st);
        }
        "highlighter" => {
            poly(&[(-7.0, 8.0), (-3.0, 2.0), (4.0, -6.0), (7.0, -3.0), (0.0, 4.0), (-7.0, 8.0)]);
            seg((-5.0, 4.5), (-1.5, 6.5));
        }
        "eraser" => {
            poly(&[(-8.0, 3.0), (1.0, -6.0), (7.0, 0.0), (1.0, 7.0), (-4.0, 7.0), (-8.0, 3.0)]);
            seg((-4.0, -1.0), (3.0, 6.0));
        }
        "lasso" => {
            let pts: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let a = 0.6 + i as f32 / 24.0 * 5.4;
                    (8.0 * a.cos(), 5.0 * a.sin() - 2.0)
                })
                .collect();
            poly(&pts);
            poly(&[(3.5, 2.0), (1.5, 6.5), (-0.5, 4.5)]);
        }
        "select" => {
            poly(&[(-5.0, -7.0), (5.0, 1.0), (0.5, 1.5), (3.0, 7.0), (1.0, 8.0), (-1.5, 2.5), (-5.0, 5.5), (-5.0, -7.0)]);
        }
        "square" => {
            p.rect_stroke(Rect::from_center_size(c, vec2(15.0 * k, 15.0 * k)), 1.5, st, StrokeKind::Middle);
        }
        "space" => {
            seg((-8.0, 0.0), (8.0, 0.0));
            poly(&[(-3.0, -5.0), (0.0, -8.0), (3.0, -5.0)]);
            seg((0.0, -8.0), (0.0, -2.0));
            poly(&[(-3.0, 5.0), (0.0, 8.0), (3.0, 5.0)]);
            seg((0.0, 8.0), (0.0, 2.0));
        }
        "magic" => {
            poly(&[(-7.0, 7.0), (-6.0, 3.0), (3.5, -6.5), (6.5, -3.5), (-3.0, 6.0), (-7.0, 7.0)]);
            for (x, y) in [(5.5, 5.5), (-4.5, -5.5), (7.5, -8.0)] {
                seg((x - 2.0, y), (x + 2.0, y));
                seg((x, y - 2.0), (x, y + 2.0));
            }
        }
        "sliders" => {
            seg((-8.0, -3.5), (8.0, -3.5));
            seg((-8.0, 3.5), (8.0, 3.5));
            p.circle_stroke(v(3.0, -3.5), 2.6 * k, st);
            p.circle_stroke(v(-3.0, 3.5), 2.6 * k, st);
        }
        "tutor" => {
            p.add(egui::Shape::closed_line(vec![v(-9.0, -2.5), v(0.0, -7.0), v(9.0, -2.5), v(0.0, 2.0)], st));
            poly(&[(-5.0, 0.0), (-5.0, 5.0), (0.0, 7.0), (5.0, 5.0), (5.0, 0.0)]);
            seg((9.0, -2.5), (9.0, 3.0));
        }
        "list" => {
            p.rect_stroke(Rect::from_center_size(c, vec2(15.0 * k, 15.0 * k)), 2.0, st, StrokeKind::Middle);
            for y in [-3.0, 0.5, 4.0] {
                seg((-4.0, y), (4.0, y));
            }
        }
        "theme" => {
            arc(0.0, 0.0, 8.0, 0.0, tau);
            seg((0.0, -8.0), (0.0, 8.0));
            for y in [-5.0f32, -2.0, 1.0, 4.0] {
                let w = (64.0 - y * y).sqrt();
                seg((0.0, y), (w * 0.9, y));
            }
        }
        "paper" => {
            p.rect_stroke(Rect::from_center_size(c, vec2(15.0 * k, 16.0 * k)), 1.5, st, StrokeKind::Middle);
            seg((-3.0, -8.0), (-3.0, 8.0));
            seg((0.0, -3.0), (5.0, -3.0));
            seg((0.0, 1.0), (5.0, 1.0));
        }
        "hand" => {
            for i in 0..4 {
                let x = -4.5 + i as f32 * 3.0;
                seg((x, -6.0 + (i as f32 - 1.5).abs()), (x, 2.0));
            }
            poly(&[(-7.0, 0.0), (-4.5, 8.0), (5.0, 8.0), (6.0, 1.0)]);
        }
        "keyboard" => {
            p.rect_stroke(Rect::from_center_size(c, vec2(18.0 * k, 12.0 * k)), 1.5, st, StrokeKind::Middle);
            for x in [-5.0, -1.5, 2.0, 5.0] {
                seg((x, -2.0), (x + 0.5, -2.0));
            }
            seg((-4.0, 2.5), (4.0, 2.5));
        }
        "person" => {
            arc(0.0, -3.5, 4.0, 0.0, tau);
            arc(0.0, 9.0, 8.0, -2.8, -0.35);
        }
        "info" => {
            arc(0.0, 0.0, 8.5, 0.0, tau);
            seg((0.0, -1.0), (0.0, 5.0));
            p.circle_filled(v(0.0, -4.5), 1.2 * k, col);
        }
        "zoom_fit" => {
            poly(&[(2.0, -7.0), (7.0, -7.0), (7.0, -2.0)]);
            seg((7.0, -7.0), (1.5, -1.5));
            poly(&[(-2.0, 7.0), (-7.0, 7.0), (-7.0, 2.0)]);
            seg((-7.0, 7.0), (-1.5, 1.5));
        }
        "sparkle" => {
            let pts: Vec<Pos2> = (0..8)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    let r = if i % 2 == 0 { 8.0 } else { 2.2 };
                    v(r * a.sin(), -r * a.cos())
                })
                .collect();
            for i in 0..8 {
                p.add(egui::Shape::convex_polygon(vec![v(0.0, 0.0), pts[i], pts[(i + 1) % 8]], col, Stroke::NONE));
            }
        }
        _ => {}
    }
}

// ------------------------------------------------------------------ small widgets

fn search_box(ui: &mut egui::Ui, rect: Rect, text: &mut String, hint: &str, pal: &Pal) -> egui::Response {
    let p = ui.painter().clone();
    p.rect_filled(rect, 6.0, pal.input);
    p.rect_stroke(rect, 6.0, Stroke::new(1.0, pal.input_line), StrokeKind::Inside);
    line_icon(&p, "search", pos2(rect.left() + 21.0, rect.center().y), 15.0, pal.muted);
    let inner = Rect::from_min_max(pos2(rect.left() + 38.0, rect.top() + 2.0), pos2(rect.right() - 10.0, rect.bottom() - 2.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().interact_size.y = 20.0;
    child.add(
        egui::TextEdit::singleline(text)
            .id_salt(("search-box", hint))
            .frame(egui::Frame::NONE)
            .hint_text(egui::RichText::new(hint).color(pal.faint).font(sans(15.0)))
            .font(sans(15.0))
            .text_color(pal.text)
            .desired_width(inner.width()),
    )
}

fn pill_button(ui: &mut egui::Ui, rect: Rect, label: &str, fg: Color32, pal: &Pal) -> egui::Response {
    let r = ui.interact(rect, ui.id().with(("pill", label, rect.min.x as i32, rect.min.y as i32)), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 7.0, if r.hovered() { pal.card_hi } else { pal.card });
    p.rect_stroke(rect, 7.0, Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, semibold(14.5), fg);
    r
}

pub fn toggle(ui: &mut egui::Ui, on: &mut bool, pal: &Pal) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let p = ui.painter();
    p.rect_filled(rect, 12.0, if *on { pal.accent } else { pal.card_line });
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    p.circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
    resp.clicked()
}

pub fn segmented(ui: &mut egui::Ui, options: &[&str], selected: &mut String, pal: &Pal) -> bool {
    let widths: Vec<f32> = options.iter().map(|o| ui.painter().layout_no_wrap(o.to_string(), sans(14.5), pal.text).size().x + 34.0).collect();
    let w: f32 = widths.iter().sum::<f32>() + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 42.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, 9.0, pal.input);
    p.rect_stroke(rect, 9.0, Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
    let mut x = rect.left() + 4.0;
    let mut changed = false;
    for (o, ow) in options.iter().zip(widths) {
        let r = Rect::from_min_size(pos2(x, rect.top() + 4.0), vec2(ow, 34.0));
        let resp = ui.interact(r, ui.id().with(("seg", *o, rect.min.x as i32, rect.min.y as i32)), Sense::click());
        let on = selected == o;
        if on {
            p.rect_filled(r, 7.0, pal.card_hi);
            p.rect_stroke(r, 7.0, Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
        }
        p.text(r.center(), Align2::CENTER_CENTER, *o, medium(14.5), if on { pal.text } else { pal.muted });
        if resp.clicked() && !on {
            *selected = o.to_string();
            changed = true;
        }
        x += ow;
    }
    changed
}

fn section_heading(p: &egui::Painter, pos: Pos2, right: f32, label: &str, pal: &Pal) {
    let g = p.layout_no_wrap(label.to_string(), serif(TEXT_XL), pal.text);
    let w = g.size().x;
    let h = g.size().y;
    p.galley(pos, g, pal.text);
    p.line_segment([pos2(pos.x + w + 22.0, pos.y + h * 0.55), pos2(right, pos.y + h * 0.55)], Stroke::new(1.0, pal.line));
}

/// A tiny drawing of a page's ink and text for cards.
pub fn draw_thumb(p: &egui::Painter, rect: Rect, page: &Page, ink: Color32) {
    let s = rect.width() / PAGE_WIDTH * 1.25;
    let ox = rect.left() - 60.0 * s;
    let oy = rect.top() + 6.0 - 50.0 * s;
    let clip = p.with_clip_rect(rect);
    let map = |x: f32, y: f32| pos2(ox + x * s, oy + y * s);
    for el in &page.elements {
        match &el.kind {
            ElementKind::Stroke { pts, style, color, .. } => {
                if pts.len() < 2 {
                    continue;
                }
                let col = if *style == PenStyle::Highlighter {
                    Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 80)
                } else if color[0] < 70 && color[1] < 70 && color[2] < 70 {
                    ink
                } else {
                    model_c(*color)
                };
                let step = (pts.len() / 60).max(1);
                clip.line(pts.iter().step_by(step).map(|q| map(q.x, q.y)).collect(), Stroke::new(1.3, col));
            }
            ElementKind::Shape { a, b, .. } => {
                clip.rect_stroke(Rect::from_two_pos(map(a.0, a.1), map(b.0, b.1)), 0.0, Stroke::new(1.0, ink), StrokeKind::Middle);
            }
            ElementKind::Text { text, size, .. } => {
                let fs = (size * s).max(3.5);
                let g = clip.layout(text.clone(), sans(fs), ink.gamma_multiply(0.85), 800.0 * s);
                clip.galley(map(el.x, el.y), g, ink);
            }
            ElementKind::Graph { w, h, .. } => {
                let r = Rect::from_min_size(map(el.x, el.y), vec2(w * s, h * s));
                clip.rect_stroke(r, 2.0, Stroke::new(0.8, ink.gamma_multiply(0.4)), StrokeKind::Middle);
                let pts: Vec<Pos2> = (0..=30)
                    .map(|i| {
                        let t = i as f32 / 30.0;
                        pos2(r.left() + t * r.width(), r.bottom() - r.height() * (0.15 + 0.7 * (2.0 * t - 1.0).powi(2)))
                    })
                    .collect();
                clip.line(pts, Stroke::new(1.0, Color32::from_rgb(110, 150, 200)));
            }
            ElementKind::Code { w, .. } => {
                clip.rect_filled(Rect::from_min_size(map(el.x, el.y), vec2(w * s, 60.0 * s)), 2.0, ink.gamma_multiply(0.15));
            }
            ElementKind::Image { w, h, .. } => {
                clip.rect_filled(Rect::from_min_size(map(el.x, el.y), vec2(w * s, h * s)), 0.0, ink.gamma_multiply(0.12));
            }
        }
    }
}

fn draw_cover(p: &egui::Painter, rect: Rect, title: &str, color: [u8; 3]) {
    let base = Color32::from_rgb(color[0], color[1], color[2]);
    p.rect_filled(rect, egui::CornerRadius { nw: 3, sw: 3, ne: 5, se: 5 }, base);
    let spine = Rect::from_min_size(rect.min, vec2(13.0, rect.height()));
    p.rect_filled(spine, egui::CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 }, base.gamma_multiply(0.72));
    let edge = Rect::from_min_max(pos2(rect.right() - 5.0, rect.top() + 3.0), pos2(rect.right() - 1.0, rect.bottom() - 3.0));
    p.rect_filled(edge, 1.0, Color32::from_rgb(236, 232, 222));
    let g = p.layout(title.to_string(), semibold(20.0), Color32::WHITE, rect.width() - 50.0);
    let gh = g.size().y;
    p.galley(pos2(rect.left() + 31.0, rect.top() + 24.0), g, Color32::WHITE);
    p.line_segment([pos2(rect.left() + 31.0, rect.top() + 32.0 + gh), pos2(rect.right() - 18.0, rect.top() + 32.0 + gh)], Stroke::new(1.0, Color32::from_white_alpha(130)));
}

// ------------------------------------------------------------------ App: shell

impl App {
    pub fn pal(&self) -> Pal {
        pal_for(&self.lib.settings.theme)
    }

    fn drag_strip(&self, ui: &mut egui::Ui, rect: Rect) {
        let r = ui.interact(rect, ui.id().with(("window-drag", rect.min.x as i32)), Sense::click_and_drag());
        if r.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if r.double_clicked() {
            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
    }

    pub fn book_count(&self) -> usize {
        self.lib.shelves.iter().map(|s| s.notebooks.iter().filter(|n| !n.trashed).count()).sum()
    }

    /// New page: in the open book's open section, or the first book.
    pub fn new_page_anywhere(&mut self) {
        let cur_ok = self.lib.page(self.cur).is_some() && !self.lib.shelves[self.cur.0].notebooks[self.cur.1].trashed;
        if !cur_ok {
            if let Some(k) = self.lib.all_pages().first().cloned() {
                self.cur = k;
            } else {
                let nb = Notebook::new("My notebook", [80, 96, 80], vec![Section { id: new_id(), title: "Notes".into(), pages: vec![Page::new("Untitled page")] }]);
                if self.lib.shelves.is_empty() {
                    self.lib.shelves.push(Shelf { id: new_id(), title: "My books".into(), notebooks: vec![] });
                }
                self.lib.shelves[0].notebooks.push(nb);
                let n = self.lib.shelves[0].notebooks.len() - 1;
                self.open_page((0, n, 0, 0));
                return;
            }
        }
        self.new_page();
        self.view = View::Editor;
    }

    pub fn nav_sidebar(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, pal.side);
        p.line_segment([full.right_top(), full.right_bottom()], Stroke::new(1.0, pal.line));
        self.drag_strip(ui, Rect::from_min_size(full.min + vec2(80.0, 0.0), vec2(full.width() - 80.0, 44.0)));
        let x0 = full.left() + 12.0;
        let w = full.width() - 24.0;
        p.text(pos2(full.left() + 22.0, full.top() + 96.0), Align2::LEFT_CENTER, "OpenDerive", FontId::new(26.0, FontFamily::Name("serif-regular".into())), pal.text);
        let np = Rect::from_min_size(pos2(x0, full.top() + 136.0), vec2(w, 42.0));
        let r = ui.interact(np, ui.id().with("newpage"), Sense::click());
        p.rect_filled(np, 6.0, if r.hovered() { pal.accent.gamma_multiply(1.12) } else { pal.accent });
        line_icon(&p, "plus", pos2(np.left() + 24.0, np.center().y), 17.0, pal.accent_text);
        p.text(pos2(np.left() + 46.0, np.center().y), Align2::LEFT_CENTER, "New page", semibold(15.0), pal.accent_text);
        if r.clicked() {
            self.new_page_anywhere();
        }
        let items: [(&str, &str, View); 5] = [("Home", "home", View::Home), ("Library", "library", View::Library), ("Recent", "recent", View::Recent), ("Graph", "graph", View::Graph), ("Trash", "trash", View::Trash)];
        let mut y = full.top() + 200.0;
        let books = self.book_count();
        for (label, icon, view) in items {
            let rr = Rect::from_min_size(pos2(x0, y), vec2(w, 44.0));
            let resp = ui.interact(rr, ui.id().with(("nav", label)), Sense::click());
            let active = view == self.view;
            if active {
                p.rect_filled(rr, 6.0, pal.sel);
                p.rect_filled(Rect::from_min_size(pos2(full.left() + 1.0, rr.top() + 11.0), vec2(3.0, 22.0)), 1.5, pal.accent);
            } else if resp.hovered() {
                p.rect_filled(rr, 6.0, pal.sel.gamma_multiply(0.6));
            }
            let col = if active { pal.text } else { pal.muted };
            line_icon(&p, icon, pos2(rr.left() + 24.0, rr.center().y), 19.0, col);
            p.text(pos2(rr.left() + 50.0, rr.center().y), Align2::LEFT_CENTER, label, semibold(14.5), col);
            if label == "Library" && books > 0 {
                p.text(pos2(rr.right() - 16.0, rr.center().y), Align2::RIGHT_CENTER, books.to_string(), sans(13.5), pal.muted);
            }
            if resp.clicked() {
                self.view = view;
            }
            y += 48.0;
        }
        let sy = full.bottom() - 122.0;
        let rr = Rect::from_min_size(pos2(x0, sy), vec2(w, 44.0));
        let resp = ui.interact(rr, ui.id().with("nav-settings"), Sense::click());
        if self.settings_open {
            p.rect_filled(rr, 6.0, pal.sel);
        } else if resp.hovered() {
            p.rect_filled(rr, 6.0, pal.sel.gamma_multiply(0.6));
        }
        line_icon(&p, "settings", pos2(rr.left() + 24.0, rr.center().y), 19.0, pal.muted);
        p.text(pos2(rr.left() + 50.0, rr.center().y), Align2::LEFT_CENTER, "Settings", semibold(14.5), pal.muted);
        if resp.clicked() {
            self.settings_open = true;
        }
        p.line_segment([pos2(full.left(), full.bottom() - 66.0), pos2(full.right(), full.bottom() - 66.0)], Stroke::new(1.0, pal.line));
        let (name, sub) = self.account_lines();
        let ar = Rect::from_min_max(pos2(full.left(), full.bottom() - 66.0), full.right_bottom());
        let aresp = ui.interact(ar, ui.id().with("acct"), Sense::click());
        let clip = p.with_clip_rect(Rect::from_min_max(ar.min, pos2(ar.right() - 40.0, ar.bottom())));
        clip.text(pos2(full.left() + 18.0, full.bottom() - 44.0), Align2::LEFT_CENTER, name, semibold(14.5), pal.text);
        clip.text(pos2(full.left() + 18.0, full.bottom() - 23.0), Align2::LEFT_CENTER, sub, sans(13.0), pal.muted);
        line_icon(&p, "chevron_up", pos2(full.right() - 26.0, full.bottom() - 34.0), 14.0, pal.muted);
        if aresp.clicked() {
            self.settings_open = true;
            self.settings_section = 8;
        }
    }

    pub fn account_lines(&self) -> (String, String) {
        match self.lib.settings.ai_provider.as_str() {
            "chatgpt" => {
                return match self.codex.lock().ok().and_then(|g| g.clone()) {
                    Some(s) if s.ready() => ("ChatGPT plan".into(), "Signed in with Codex".into()),
                    Some(_) => ("ChatGPT not connected".into(), "Open Settings → Connections".into()),
                    None => ("Checking ChatGPT…".into(), "Notes stay on this Mac".into()),
                };
            }
            "api_key" => return ("Claude API key".into(), "Billed per use".into()),
            "offline" => return ("Built-in reader".into(), "No AI · notes stay on this Mac".into()),
            _ => {}
        }
        let st = self.claude.lock().ok().and_then(|g| g.clone());
        match st {
            Some(s) if s.ready() => (s.plan_label(), if s.email.is_empty() { "Signed in with Claude Code".into() } else { s.email.clone() }),
            Some(s) if s.cli_path.is_some() => ("Claude not signed in".into(), "Open Settings → Connections".into()),
            Some(_) => ("Claude Code not found".into(), "Notes stay on this Mac".into()),
            None => ("Checking Claude…".into(), "Notes stay on this Mac".into()),
        }
    }

    // ------------------------------------------------------------------ views

    fn view_header(&mut self, ui: &mut egui::Ui, title: &str, hint: &str, which: u8) {
        let pal = self.pal();
        let full = ui.max_rect();
        let left = full.left() + 48.0;
        let g = ui.painter().layout_no_wrap(title.to_string(), serif(TEXT_3XL), pal.text);
        let tw = g.size().x;
        ui.painter().galley(pos2(left, full.top() + 78.0), g, pal.text);
        let sb = Rect::from_min_size(pos2(left + tw.max(130.0) + 50.0, full.top() + 80.0), vec2(330.0, 40.0));
        let mut q = match which {
            0 => std::mem::take(&mut self.nav_search),
            1 => std::mem::take(&mut self.library_search),
            2 => std::mem::take(&mut self.recent_search),
            _ => std::mem::take(&mut self.trash_search),
        };
        search_box(ui, sb, &mut q, hint, &pal);
        match which {
            0 => self.nav_search = q,
            1 => self.library_search = q,
            2 => self.recent_search = q,
            _ => self.trash_search = q,
        }
    }

    pub fn home_view(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, pal.bg);
        self.drag_strip(ui, Rect::from_min_size(full.min, vec2(full.width(), 40.0)));
        self.view_header(ui, "Home", "Search OpenDerive", 0);
        let left = full.left() + 48.0;
        let right = full.right() - 44.0;
        let mut open: Option<PageKey> = None;
        let mut star: Option<PageKey> = None;
        let mut trash: Option<PageKey> = None;
        let mut open_book: Option<(usize, usize)> = None;
        let area = Rect::from_min_max(pos2(full.left(), full.top() + 146.0), full.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let docs = if self.nav_search.trim().is_empty() { vec![] } else { self.docs() };
        egui::ScrollArea::vertical().id_salt("home-scroll").show(&mut child, |ui| {
            let top = ui.max_rect().top();
            let p = ui.painter().clone();
            if !self.nav_search.trim().is_empty() {
                let hits = search::search(&docs, &self.nav_search);
                let mut y = top + 20.0;
                p.text(pos2(left, y), Align2::LEFT_TOP, format!("{} result{}", hits.len(), if hits.len() == 1 { "" } else { "s" }), sans(14.0), pal.muted);
                y += 34.0;
                for h in hits {
                    let r = Rect::from_min_size(pos2(left, y), vec2(right - left, 64.0));
                    let resp = ui.interact(r, ui.id().with(("hit", h.page_id)), Sense::click());
                    if resp.hovered() {
                        p.rect_filled(r, 6.0, pal.card);
                    }
                    p.text(pos2(left + 14.0, y + 20.0), Align2::LEFT_CENTER, &h.title, sans(16.0), pal.text);
                    p.text(pos2(left + 14.0, y + 44.0), Align2::LEFT_CENTER, &h.snippet, sans(13.5), pal.muted);
                    p.line_segment([pos2(left, r.bottom()), pos2(right, r.bottom())], Stroke::new(1.0, pal.line));
                    if resp.clicked() {
                        open = self.lib.find_page(h.page_id);
                    }
                    y += 66.0;
                }
                ui.allocate_space(vec2(right - left, (y - top).max(10.0)));
                return;
            }
            section_heading(&p, pos2(left, top + 4.0), right, "Recent pages", &pal);
            let mut pages: Vec<(f64, PageKey)> = self.lib.all_pages().into_iter().filter_map(|k| self.lib.page(k).map(|pg| (pg.opened.max(pg.modified), k))).collect();
            pages.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            let (cw, ch, gap) = (206.0, 292.0, 22.0);
            let per_row = (((right - left) + gap) / (cw + gap)).floor().max(1.0) as usize;
            let mut y = top + 70.0;
            let shown: Vec<PageKey> = pages.iter().take(per_row.min(8)).map(|x| x.1).collect();
            for (i, k) in shown.iter().enumerate() {
                let x = left + i as f32 * (cw + gap);
                let r = Rect::from_min_size(pos2(x, y), vec2(cw, ch));
                let resp = ui.interact(r, ui.id().with(("card", *k)), Sense::click());
                let Some(pg) = self.lib.page(*k) else { continue };
                let book = &self.lib.shelves[k.0].notebooks[k.1];
                p.rect_filled(r, 7.0, pal.card);
                p.rect_stroke(r, 7.0, Stroke::new(1.0, if resp.hovered() { pal.input_line } else { pal.card_line }), StrokeKind::Inside);
                let thumb = Rect::from_min_size(r.min + vec2(1.0, 1.0), vec2(cw - 2.0, 208.0));
                p.rect_filled(thumb, egui::CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 }, pal.card_hi);
                draw_thumb(&p, thumb.shrink(6.0), pg, pal.text);
                let tg = p.layout_no_wrap(book.title.clone(), semibold(13.0), Color32::WHITE);
                let tr = Rect::from_min_size(pos2(r.left() + 18.0, r.top() - 12.0), vec2(tg.size().x + 16.0, 24.0));
                p.rect_filled(tr, 2.0, Color32::from_rgb(book.color[0], book.color[1], book.color[2]));
                p.galley(pos2(tr.left() + 8.0, tr.center().y - tg.size().y / 2.0), tg, Color32::WHITE);
                let sr = Rect::from_center_size(pos2(r.right() - 36.0, r.top() + 36.0), vec2(30.0, 30.0));
                let sresp = ui.interact(sr, ui.id().with(("star", *k)), Sense::click());
                p.circle_filled(sr.center(), 15.0, pal.card);
                line_icon(&p, if pg.starred { "star_filled" } else { "star" }, sr.center(), 15.0, if pg.starred { Color32::from_rgb(214, 180, 90) } else { pal.text });
                if sresp.clicked() {
                    star = Some(*k);
                }
                let tclip = p.with_clip_rect(Rect::from_min_max(pos2(r.left(), r.top() + 210.0), pos2(r.right() - 10.0, r.bottom())));
                tclip.text(pos2(r.left() + 20.0, r.top() + 240.0), Align2::LEFT_CENTER, &pg.title, semibold(15.0), pal.text);
                p.text(pos2(r.left() + 20.0, r.top() + 268.0), Align2::LEFT_CENTER, ago(pg.opened.max(pg.modified)), sans(13.5), pal.muted);
                let dr = Rect::from_center_size(pos2(r.right() - 30.0, r.top() + 266.0), vec2(28.0, 22.0));
                let dresp = ui.interact(dr, ui.id().with(("dots", *k)), Sense::click());
                line_icon(&p, "dots", dr.center(), 15.0, pal.muted);
                let starred = pg.starred;
                egui::Popup::menu(&dresp).show(|ui| {
                    if ui.button("Open").clicked() {
                        open = Some(*k);
                    }
                    if ui.button(if starred { "Unstar" } else { "Star" }).clicked() {
                        star = Some(*k);
                    }
                    if ui.button("Move to trash").clicked() {
                        trash = Some(*k);
                    }
                });
                if resp.clicked() {
                    open = Some(*k);
                }
            }
            if shown.is_empty() {
                p.text(pos2(left, y + 20.0), Align2::LEFT_TOP, "No pages yet. Press New page to start writing.", sans(15.0), pal.muted);
            }
            y += ch + 54.0;
            section_heading(&p, pos2(left, y), right, "Recent books", &pal);
            y += 66.0;
            let mut books: Vec<(f64, usize, usize)> = vec![];
            for (si, s) in self.lib.shelves.iter().enumerate() {
                for (ni, n) in s.notebooks.iter().enumerate() {
                    if n.trashed {
                        continue;
                    }
                    let last = n.sections.iter().flat_map(|c| c.pages.iter()).map(|p| p.opened.max(p.modified)).fold(n.opened, f64::max);
                    books.push((last, si, ni));
                }
            }
            books.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            for (i, (_, si, ni)) in books.iter().take(per_row).enumerate() {
                let x = left + i as f32 * (cw + gap);
                let r = Rect::from_min_size(pos2(x, y), vec2(cw, 270.0));
                let resp = ui.interact(r, ui.id().with(("book", *si, *ni)), Sense::click());
                let n = &self.lib.shelves[*si].notebooks[*ni];
                draw_cover(&p, r, &n.title, n.color);
                if resp.hovered() {
                    p.rect_stroke(r.expand(2.0), 6.0, Stroke::new(1.0, pal.input_line), StrokeKind::Outside);
                }
                if resp.clicked() {
                    open_book = Some((*si, *ni));
                }
            }
            ui.allocate_space(vec2(right - left, y + 300.0 - top));
        });
        if let Some(k) = star {
            if let Some(pg) = self.lib.page_mut(k) {
                pg.starred = !pg.starred;
            }
            self.dirty_save = Some(now_ms());
        }
        if let Some(k) = trash {
            self.trash_page(k);
        }
        if let Some(k) = open {
            self.open_page(k);
        }
        if let Some((s, n)) = open_book {
            self.open_book(s, n);
        }
    }

    pub fn open_book(&mut self, s: usize, n: usize) {
        let nb = &self.lib.shelves[s].notebooks[n];
        let mut best: Option<(f64, PageKey)> = None;
        for (ci, c) in nb.sections.iter().enumerate() {
            for (pi, pg) in c.pages.iter().enumerate() {
                if pg.trashed {
                    continue;
                }
                let t = pg.opened.max(pg.modified);
                if best.map(|b| t > b.0).unwrap_or(true) {
                    best = Some((t, (s, n, ci, pi)));
                }
            }
        }
        match best {
            Some((_, k)) => self.open_page(k),
            None => {
                let nbm = &mut self.lib.shelves[s].notebooks[n];
                if nbm.sections.is_empty() {
                    nbm.sections.push(Section { id: new_id(), title: "Notes".into(), pages: vec![] });
                }
                nbm.sections[0].pages.push(Page::new("Untitled page"));
                let pi = nbm.sections[0].pages.len() - 1;
                self.open_page((s, n, 0, pi));
            }
        }
        self.lib.shelves[s].notebooks[n].opened = now_ms();
    }

    pub fn trash_page(&mut self, k: PageKey) {
        if let Some(p) = self.lib.page_mut(k) {
            p.trashed = true;
            p.trashed_at = now_ms();
        }
        self.dirty_save = Some(now_ms());
        if k == self.cur && self.view == View::Editor {
            self.view = View::Home;
        }
    }

    pub fn library_view(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, pal.bg);
        self.drag_strip(ui, Rect::from_min_size(full.min, vec2(full.width(), 40.0)));
        self.view_header(ui, "Library", "Search books", 1);
        let left = full.left() + 48.0;
        let right = full.right() - 44.0;
        let nb_btn = Rect::from_min_size(pos2(right - 116.0, full.top() + 80.0), vec2(116.0, 40.0));
        if pill_button(ui, nb_btn, "New book", pal.text, &pal).clicked() {
            let n = self.book_count();
            let colors = [[80, 96, 80], [70, 96, 130], [150, 100, 70], [110, 84, 130], [120, 72, 72]];
            let nb = Notebook::new("New book", colors[n % colors.len()], vec![Section { id: new_id(), title: "Notes".into(), pages: vec![Page::new("Untitled page")] }]);
            if self.lib.shelves.is_empty() {
                self.lib.shelves.push(Shelf { id: new_id(), title: "My books".into(), notebooks: vec![] });
            }
            self.lib.shelves[0].notebooks.push(nb);
            self.dirty_save = Some(now_ms());
        }
        let shelf_btn = Rect::from_min_size(pos2(right - 244.0, full.top() + 80.0), vec2(116.0, 40.0));
        if pill_button(ui, shelf_btn, "New shelf", pal.muted, &pal).clicked() {
            self.lib.shelves.push(Shelf { id: new_id(), title: "New shelf".into(), notebooks: vec![] });
            self.dirty_save = Some(now_ms());
        }
        let q = self.library_search.to_lowercase();
        let area = Rect::from_min_max(pos2(full.left(), full.top() + 146.0), full.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let mut open: Option<(usize, usize)> = None;
        let mut trash: Option<(usize, usize)> = None;
        let mut recolor: Option<(usize, usize)> = None;
        let mut rename: Option<(usize, usize)> = None;
        let mut move_to: Option<(usize, usize, usize)> = None;
        let shelf_names: Vec<String> = self.lib.shelves.iter().map(|s| s.title.clone()).collect();
        egui::ScrollArea::vertical().id_salt("lib-scroll").show(&mut child, |ui| {
            let top = ui.max_rect().top();
            let p = ui.painter().clone();
            let mut y = top + 4.0;
            let (cw, chh, gap) = (180.0, 236.0, 26.0);
            let per_row = (((right - left) + gap) / (cw + gap)).floor().max(1.0) as usize;
            for (si, shelf) in self.lib.shelves.iter().enumerate() {
                let books: Vec<usize> = shelf.notebooks.iter().enumerate().filter(|(_, n)| !n.trashed && (q.is_empty() || n.title.to_lowercase().contains(&q))).map(|(i, _)| i).collect();
                section_heading(&p, pos2(left, y), right, &shelf.title, &pal);
                y += 58.0;
                if books.is_empty() {
                    p.text(pos2(left, y), Align2::LEFT_TOP, if q.is_empty() { "No books yet" } else { "No books found" }, sans(14.5), pal.muted);
                    y += 50.0;
                    continue;
                }
                for (i, ni) in books.iter().enumerate() {
                    let x = left + (i % per_row) as f32 * (cw + gap);
                    let yy = y + (i / per_row) as f32 * (chh + 64.0);
                    let r = Rect::from_min_size(pos2(x, yy), vec2(cw, chh));
                    let resp = ui.interact(r, ui.id().with(("libbook", si, *ni)), Sense::click());
                    let n = &shelf.notebooks[*ni];
                    draw_cover(&p, r, &n.title, n.color);
                    if resp.hovered() {
                        p.rect_stroke(r.expand(2.0), 6.0, Stroke::new(1.0, pal.input_line), StrokeKind::Outside);
                    }
                    let count: usize = n.sections.iter().map(|s| s.pages.iter().filter(|p| !p.trashed).count()).sum();
                    p.text(pos2(x + 2.0, yy + chh + 18.0), Align2::LEFT_CENTER, &n.title, semibold(15.0), pal.text);
                    p.text(pos2(x + 2.0, yy + chh + 40.0), Align2::LEFT_CENTER, format!("{count} page{}", if count == 1 { "" } else { "s" }), sans(13.5), pal.muted);
                    if resp.clicked() {
                        open = Some((si, *ni));
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Open").clicked() {
                            open = Some((si, *ni));
                        }
                        if ui.button("Rename").clicked() {
                            rename = Some((si, *ni));
                        }
                        if ui.button("Change colour").clicked() {
                            recolor = Some((si, *ni));
                        }
                        if shelf_names.len() > 1 {
                            ui.menu_button("Move to shelf", |ui| {
                                for (ti, t) in shelf_names.iter().enumerate() {
                                    if ti != si && ui.button(t).clicked() {
                                        move_to = Some((si, *ni, ti));
                                    }
                                }
                            });
                        }
                        if ui.button("Move to trash").clicked() {
                            trash = Some((si, *ni));
                        }
                    });
                }
                let rows = books.len().div_ceil(per_row);
                y += rows as f32 * (chh + 64.0) + 16.0;
            }
            ui.allocate_space(vec2(right - left, y - top + 40.0));
        });
        if let Some(k) = open {
            self.open_book(k.0, k.1);
        }
        if let Some((s, n)) = trash {
            let nb = &mut self.lib.shelves[s].notebooks[n];
            nb.trashed = true;
            nb.trashed_at = now_ms();
            self.dirty_save = Some(now_ms());
        }
        if let Some((s, n)) = recolor {
            let colors = [[80, 96, 80], [70, 96, 130], [150, 100, 70], [110, 84, 130], [120, 72, 72], [60, 110, 110]];
            let nb = &mut self.lib.shelves[s].notebooks[n];
            let i = colors.iter().position(|c| *c == nb.color).map(|i| (i + 1) % colors.len()).unwrap_or(0);
            nb.color = colors[i];
            self.dirty_save = Some(now_ms());
        }
        if let Some((s, n, t)) = move_to {
            let nb = self.lib.shelves[s].notebooks.remove(n);
            self.lib.shelves[t].notebooks.push(nb);
            self.cur = self.lib.all_pages().first().cloned().unwrap_or((0, 0, 0, 0));
            self.dirty_save = Some(now_ms());
        }
        if let Some((s, n)) = rename {
            self.rename_book = Some((s, n, self.lib.shelves[s].notebooks[n].title.clone()));
        }
        self.rename_book_window(ui.ctx());
    }

    fn rename_book_window(&mut self, ctx: &egui::Context) {
        let Some((s, n, mut t)) = self.rename_book.take() else { return };
        let mut done = false;
        let mut cancel = false;
        egui::Window::new("Rename book").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.text_edit_singleline(&mut t).request_focus();
            ui.horizontal(|ui| {
                done = ui.button("Save").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                cancel = ui.button("Cancel").clicked();
            });
        });
        if done {
            self.lib.shelves[s].notebooks[n].title = t;
            self.dirty_save = Some(now_ms());
        } else if !cancel {
            self.rename_book = Some((s, n, t));
        }
    }

    pub fn recent_view(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, pal.bg);
        self.drag_strip(ui, Rect::from_min_size(full.min, vec2(full.width(), 40.0)));
        self.view_header(ui, "Recent", "Search recent notes", 2);
        let left = full.left() + 48.0;
        let right = full.right() - 44.0;
        let clear = Rect::from_min_size(pos2(right - 86.0, full.top() + 80.0), vec2(86.0, 40.0));
        if pill_button(ui, clear, "Clear", pal.text, &pal).clicked() {
            for k in self.lib.all_pages() {
                if let Some(p) = self.lib.page_mut(k) {
                    p.opened = 0.0;
                }
            }
            self.lib.settings.recent_cleared_at = now_ms();
            self.dirty_save = Some(now_ms());
        }
        let q = self.recent_search.to_lowercase();
        let cleared = self.lib.settings.recent_cleared_at;
        let mut rows: Vec<(f64, PageKey)> = self
            .lib
            .all_pages()
            .into_iter()
            .filter_map(|k| self.lib.page(k).map(|p| (p.opened.max(if p.modified > cleared { p.modified } else { 0.0 }), k)))
            .filter(|(t, k)| *t > 0.0 && (q.is_empty() || self.lib.page(*k).map(|p| p.title.to_lowercase().contains(&q)).unwrap_or(false)))
            .collect();
        rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let area = Rect::from_min_max(pos2(full.left(), full.top() + 146.0), full.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let mut open = None;
        egui::ScrollArea::vertical().id_salt("recent-scroll").show(&mut child, |ui| {
            let top = ui.max_rect().top();
            let p = ui.painter().clone();
            let mut y = top + 16.0;
            let mut last_group = "";
            let now = now_ms();
            for (t, k) in &rows {
                let age = (now - t) / 1000.0;
                let group = if age < 3600.0 {
                    "Last hour"
                } else if age < 86400.0 {
                    "Today"
                } else if age < 2.0 * 86400.0 {
                    "Yesterday"
                } else if age < 7.0 * 86400.0 {
                    "This week"
                } else {
                    "Earlier"
                };
                if group != last_group {
                    p.text(pos2(left, y), Align2::LEFT_CENTER, group, sans(14.0), pal.muted);
                    y += 24.0;
                    last_group = group;
                }
                let Some(pg) = self.lib.page(*k) else { continue };
                let nb = &self.lib.shelves[k.0].notebooks[k.1];
                let sec = &nb.sections[k.2];
                let r = Rect::from_min_size(pos2(left, y), vec2(right - left, 72.0));
                let resp = ui.interact(r, ui.id().with(("recent", *k)), Sense::click());
                if resp.hovered() {
                    p.rect_filled(r, 6.0, pal.card.gamma_multiply(0.7));
                }
                let ic = Rect::from_min_size(pos2(left + 20.0, y + 21.0), vec2(22.0, 30.0));
                p.rect_filled(ic, 2.0, Color32::from_rgb(nb.color[0], nb.color[1], nb.color[2]));
                p.rect_filled(Rect::from_min_size(ic.min, vec2(5.0, 30.0)), 1.0, Color32::from_black_alpha(60));
                p.text(pos2(left + 58.0, y + 25.0), Align2::LEFT_CENTER, &pg.title, semibold(16.0), pal.text);
                p.text(pos2(left + 58.0, y + 48.0), Align2::LEFT_CENTER, format!("{} · {}", nb.title, sec.title), sans(13.5), pal.muted);
                p.text(pos2(r.right() - 20.0, y + 36.0), Align2::RIGHT_CENTER, ago(*t), sans(13.5), pal.muted);
                p.line_segment([pos2(left, r.bottom()), pos2(right, r.bottom())], Stroke::new(1.0, pal.line));
                if resp.clicked() {
                    open = Some(*k);
                }
                y += 74.0;
            }
            if rows.is_empty() {
                p.text(pos2(left, y), Align2::LEFT_TOP, "Nothing opened recently.", sans(15.0), pal.muted);
            }
            ui.allocate_space(vec2(right - left, y - top + 40.0));
        });
        if let Some(k) = open {
            self.open_page(k);
        }
    }

    pub fn trash_view(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, pal.bg);
        self.drag_strip(ui, Rect::from_min_size(full.min, vec2(full.width(), 40.0)));
        self.view_header(ui, "Trash", "Search trash", 3);
        let left = full.left() + 48.0;
        let right = full.right() - 44.0;
        let empty = Rect::from_min_size(pos2(right - 124.0, full.top() + 80.0), vec2(124.0, 40.0));
        let do_empty = pill_button(ui, empty, "Empty trash", pal.red, &pal).clicked();
        let dd = Rect::from_min_size(pos2(right - 262.0, full.top() + 80.0), vec2(126.0, 40.0));
        let label = if self.lib.settings.trash_keep_days == 0 { "Forever".to_string() } else { format!("{} days", self.lib.settings.trash_keep_days) };
        let dresp = ui.interact(dd, ui.id().with("keep-days"), Sense::click());
        {
            let p = ui.painter();
            p.rect_filled(dd, 7.0, if dresp.hovered() { pal.card_hi } else { pal.card });
            p.rect_stroke(dd, 7.0, Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
            p.text(pos2(dd.left() + 16.0, dd.center().y), Align2::LEFT_CENTER, &label, sans(14.5), pal.text);
            line_icon(p, "chevron_down", pos2(dd.right() - 20.0, dd.center().y), 13.0, pal.text);
            p.text(pos2(dd.left() - 14.0, dd.center().y), Align2::RIGHT_CENTER, "Keep deleted items for", sans(14.5), pal.muted);
        }
        egui::Popup::menu(&dresp).show(|ui| {
            for d in [7u32, 14, 30, 60, 90, 0] {
                if ui.button(if d == 0 { "Forever".to_string() } else { format!("{d} days") }).clicked() {
                    self.lib.settings.trash_keep_days = d;
                    self.dirty_save = Some(now_ms());
                }
            }
        });
        let q = self.trash_search.to_lowercase();
        type Item = (f64, String, String, bool, (usize, usize, Option<(usize, usize)>));
        let mut items: Vec<Item> = vec![];
        for (si, s) in self.lib.shelves.iter().enumerate() {
            for (ni, n) in s.notebooks.iter().enumerate() {
                if n.trashed {
                    items.push((n.trashed_at, n.title.clone(), "Notebook".into(), true, (si, ni, None)));
                }
                for (ci, c) in n.sections.iter().enumerate() {
                    for (pi, p) in c.pages.iter().enumerate() {
                        if p.trashed {
                            items.push((p.trashed_at, p.title.clone(), format!("Page · {} / {}", n.title, c.title), false, (si, ni, Some((ci, pi)))));
                        }
                    }
                }
            }
        }
        items.retain(|i| q.is_empty() || i.1.to_lowercase().contains(&q));
        items.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let area = Rect::from_min_max(pos2(full.left(), full.top() + 146.0), full.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let mut restore = None;
        egui::ScrollArea::vertical().id_salt("trash-scroll").show(&mut child, |ui| {
            let top = ui.max_rect().top();
            let p = ui.painter().clone();
            let mut y = top + 12.0;
            for it in &items {
                let r = Rect::from_min_size(pos2(left, y), vec2(right - left, 76.0));
                line_icon(&p, if it.3 { "book" } else { "page" }, pos2(left + 28.0, y + 26.0), 18.0, pal.muted);
                p.text(pos2(left + 54.0, y + 26.0), Align2::LEFT_CENTER, &it.1, semibold(16.0), pal.text);
                let when = if it.0 > 0.0 { ago(it.0) } else { "earlier".into() };
                p.text(pos2(left + 54.0, y + 50.0), Align2::LEFT_CENTER, format!("{} · {}", it.2, when), sans(13.5), pal.muted);
                let rb = Rect::from_min_size(pos2(r.right() - 120.0, y + 16.0), vec2(100.0, 42.0));
                if pill_button(ui, rb, "Restore", pal.text, &pal).clicked() {
                    restore = Some(it.4);
                }
                p.line_segment([pos2(left, r.bottom()), pos2(right, r.bottom())], Stroke::new(1.0, pal.line));
                y += 78.0;
            }
            if items.is_empty() {
                p.text(pos2(left, y + 8.0), Align2::LEFT_TOP, "Trash is empty.", sans(15.0), pal.muted);
            }
            ui.allocate_space(vec2(right - left, y - top + 40.0));
        });
        if let Some((s, n, pg)) = restore {
            self.lib.shelves[s].notebooks[n].trashed = false;
            if let Some((c, i)) = pg {
                self.lib.shelves[s].notebooks[n].sections[c].pages[i].trashed = false;
            }
            self.dirty_save = Some(now_ms());
        }
        if do_empty && !items.is_empty() {
            for s in self.lib.shelves.iter_mut() {
                s.notebooks.retain(|n| !n.trashed);
                for n in s.notebooks.iter_mut() {
                    for c in n.sections.iter_mut() {
                        c.pages.retain(|p| !p.trashed);
                    }
                }
            }
            if self.lib.page(self.cur).is_none() {
                self.cur = self.lib.all_pages().first().cloned().unwrap_or((0, 0, 0, 0));
            }
            self.dirty_save = Some(now_ms());
        }
    }

    /// Drop trashed items older than the keep window (runs at start-up).
    pub fn purge_trash(&mut self) {
        let days = self.lib.settings.trash_keep_days;
        if days == 0 {
            return;
        }
        let cutoff = now_ms() - days as f64 * 86_400_000.0;
        for s in self.lib.shelves.iter_mut() {
            s.notebooks.retain(|n| !(n.trashed && n.trashed_at > 0.0 && n.trashed_at < cutoff));
            for n in s.notebooks.iter_mut() {
                for c in n.sections.iter_mut() {
                    c.pages.retain(|p| !(p.trashed && p.trashed_at > 0.0 && p.trashed_at < cutoff));
                }
            }
        }
    }

    // ------------------------------------------------------------------ graph

    pub fn graph_view(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, pal.bg);
        let hb = Rect::from_min_max(full.min, pos2(full.right(), full.top() + 64.0));
        p.line_segment([hb.left_bottom(), hb.right_bottom()], Stroke::new(1.0, pal.line));
        line_icon(&p, "graph", pos2(full.left() + 30.0, hb.center().y), 18.0, pal.node);
        p.text(pos2(full.left() + 50.0, hb.center().y), Align2::LEFT_CENTER, "Page graph", serif(TEXT_2XL), pal.text);
        let seg = Rect::from_min_size(pos2(full.left() + 210.0, hb.center().y - 20.0), vec2(236.0, 40.0));
        p.rect_filled(seg, 9.0, pal.input);
        p.rect_stroke(seg, 9.0, Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
        let whole = Rect::from_min_size(seg.min + vec2(4.0, 4.0), vec2(112.0, 32.0));
        let choose = Rect::from_min_size(seg.min + vec2(120.0, 4.0), vec2(112.0, 32.0));
        let wr = ui.interact(whole, ui.id().with("g-whole"), Sense::click());
        let cr = ui.interact(choose, ui.id().with("g-choose"), Sense::click());
        p.rect_filled(if self.graph.book.is_none() { whole } else { choose }, 7.0, pal.card_hi);
        p.text(whole.center(), Align2::CENTER_CENTER, "Whole library", medium(14.0), if self.graph.book.is_none() { pal.text } else { pal.muted });
        let book_name = self.graph.book.and_then(|id| self.lib.shelves.iter().flat_map(|s| s.notebooks.iter()).find(|n| n.id == id).map(|n| n.title.clone()));
        p.with_clip_rect(choose).text(choose.center(), Align2::CENTER_CENTER, book_name.unwrap_or_else(|| "Choose book".into()), sans(14.0), if self.graph.book.is_some() { pal.text } else { pal.muted });
        if wr.clicked() {
            self.graph.book = None;
        }
        let books: Vec<(u64, String)> = self.lib.shelves.iter().flat_map(|s| s.notebooks.iter()).filter(|n| !n.trashed).map(|n| (n.id, n.title.clone())).collect();
        egui::Popup::menu(&cr).show(|ui| {
            for (id, t) in &books {
                if ui.button(t).clicked() {
                    self.graph.book = Some(*id);
                }
            }
        });
        self.drag_strip(ui, Rect::from_min_max(pos2(seg.right() + 20.0, full.top()), pos2(full.right() - 360.0, hb.bottom())));
        let fb = Rect::from_min_size(pos2(full.right() - 330.0, hb.center().y - 20.0), vec2(310.0, 40.0));
        let mut find = std::mem::take(&mut self.graph.find);
        search_box(ui, fb, &mut find, "Find a page", &pal);
        self.graph.find = find;

        let canvas = Rect::from_min_max(pos2(full.left(), hb.bottom() + 1.0), full.max);
        let cresp = ui.interact(canvas, ui.id().with("g-canvas"), Sense::click_and_drag());
        let cp = p.with_clip_rect(canvas);
        let spacing = 26.0;
        let off = vec2(self.graph.pan.x.rem_euclid(spacing), self.graph.pan.y.rem_euclid(spacing));
        let dot = if self.dark() { Color32::from_rgb(44, 44, 48) } else { Color32::from_rgb(214, 214, 210) };
        let mut gy = canvas.top() + off.y;
        while gy < canvas.bottom() {
            let mut gx = canvas.left() + off.x;
            while gx < canvas.right() {
                cp.circle_filled(pos2(gx, gy), 1.1, dot);
                gx += spacing;
            }
            gy += spacing;
        }
        let (titles, ids, edges, example) = self.graph_data();
        let n = titles.len();
        let key = crate::segment::fnv1a(&format!("{:?}{}", ids, edges.len())) as u64 + n as u64;
        if key != self.graph.cache_key || self.graph.layout.len() != n {
            let e2: Vec<(usize, usize, f32)> = edges.iter().map(|e| (e.0, e.1, if e.2 == 0 { 0.9 } else { 0.5 })).collect();
            self.graph.layout = search::layout(n, &e2, 400);
            self.graph.cache_key = key;
        }
        let pos = self.graph.layout.clone();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for q in &pos {
            x0 = x0.min(q.0);
            y0 = y0.min(q.1);
            x1 = x1.max(q.0);
            y1 = y1.max(q.1);
        }
        if pos.is_empty() {
            (x0, y0, x1, y1) = (0.0, 0.0, 1.0, 1.0);
        }
        let fit = ((canvas.width() - 460.0).max(200.0) / (x1 - x0).max(1.0)).min((canvas.height() - 240.0).max(200.0) / (y1 - y0).max(1.0)).clamp(0.2, 3.0);
        let z = fit * self.graph.zoom;
        let centre = canvas.center() + vec2(-150.0, 20.0) + self.graph.pan;
        let map = |q: (f32, f32)| centre + vec2((q.0 - (x0 + x1) / 2.0) * z, (q.1 - (y0 + y1) / 2.0) * z);
        if cresp.dragged() {
            self.graph.pan += cresp.drag_delta();
        }
        if cresp.hovered() {
            let (scroll, zd, cmd) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command || i.modifiers.ctrl));
            if zd != 1.0 {
                self.graph.zoom = (self.graph.zoom * zd).clamp(0.3, 4.0);
            } else if cmd {
                self.graph.zoom = (self.graph.zoom * (1.0 + scroll.y * 0.002)).clamp(0.3, 4.0);
            } else {
                self.graph.pan += scroll;
            }
        }
        let counts = [edges.iter().filter(|e| e.2 == 0).count(), edges.iter().filter(|e| e.2 == 1).count(), edges.iter().filter(|e| e.2 == 2).count()];
        let mut degree = vec![0usize; n];
        let ecol = pal.text.gamma_multiply(0.7);
        for (a, b, kind, _) in &edges {
            let show = match kind {
                0 => self.graph.structure,
                1 => self.graph.similar,
                _ => self.graph.topic,
            };
            if !show {
                continue;
            }
            degree[*a] += 1;
            degree[*b] += 1;
            let (pa, pb) = (map(pos[*a]), map(pos[*b]));
            let st = Stroke::new(1.5, ecol);
            match kind {
                0 => {
                    cp.line_segment([pa, pb], st);
                }
                1 => {
                    cp.add(egui::Shape::dashed_line(&[pa, pb], st, 7.0, 5.0));
                }
                _ => {
                    cp.add(egui::Shape::dotted_line(&[pa, pb], ecol, 5.0, 1.2));
                }
            }
        }
        let hover = cresp.hover_pos();
        let find = self.graph.find.to_lowercase();
        let mut clicked_node = None;
        let type_cols = [Color32::from_rgb(122, 146, 122), Color32::from_rgb(110, 140, 190), Color32::from_rgb(196, 150, 90), Color32::from_rgb(170, 110, 160), Color32::from_rgb(190, 100, 100), Color32::from_rgb(100, 170, 170)];
        for i in 0..n {
            let c = map(pos[i]);
            let r = (8.0 + 1.8 * degree[i] as f32).min(16.0) * z.clamp(0.7, 1.3);
            let hot = hover.map(|h| h.distance(c) < r + 4.0).unwrap_or(false);
            let matched = !find.is_empty() && titles[i].0.to_lowercase().contains(&find);
            let dim = !find.is_empty() && !matched;
            let mut col = if self.graph.colour_by_type { type_cols[titles[i].1 % type_cols.len()] } else { pal.node };
            if hot {
                col = col.gamma_multiply(1.3);
            }
            if dim {
                col = col.gamma_multiply(0.4);
            }
            cp.circle_filled(c, r, col);
            if matched {
                cp.circle_stroke(c, r + 4.0, Stroke::new(2.0, Color32::from_rgb(214, 180, 90)));
            }
            let g = cp.layout_no_wrap(titles[i].0.clone(), semibold(14.0), pal.text);
            let lp = c + vec2(-g.size().x / 2.0, r + 5.0);
            cp.galley(lp, g, if dim { pal.faint } else { pal.text });
            if hot && cresp.clicked() {
                clicked_node = Some(i);
            }
        }
        if let Some(i) = clicked_node {
            if !example {
                if let Some(k) = self.lib.find_page(ids[i]) {
                    self.open_page(k);
                    return;
                }
            }
        }
        if example {
            let msg = "An example library. Yours will be drawn from your own pages as you write them.";
            let g = p.layout_no_wrap(msg.into(), sans(14.0), pal.muted);
            let br = Rect::from_center_size(pos2(canvas.left() + (canvas.width() - 360.0) / 2.0, canvas.top() + 52.0), vec2(g.size().x + 66.0, 42.0));
            p.rect_filled(br, 21.0, pal.side);
            p.rect_stroke(br, 21.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
            line_icon(&p, "sparkle", pos2(br.left() + 26.0, br.center().y), 14.0, pal.muted);
            p.galley(pos2(br.left() + 46.0, br.center().y - g.size().y / 2.0), g, pal.muted);
        }
        let hint = "Scroll or drag to pan · pinch or Ctrl+scroll to zoom · click a page to open it";
        let g = p.layout_no_wrap(hint.into(), sans(14.0), pal.muted);
        let hr = Rect::from_center_size(pos2(canvas.center().x, canvas.bottom() - 44.0), vec2(g.size().x + 40.0, 40.0));
        p.rect_filled(hr, 20.0, pal.side);
        p.rect_stroke(hr, 20.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
        p.galley(pos2(hr.left() + 20.0, hr.center().y - g.size().y / 2.0), g, pal.muted);
        let zc = Rect::from_min_size(pos2(canvas.right() - 64.0, canvas.bottom() - 190.0), vec2(44.0, 168.0));
        p.rect_filled(zc, 8.0, pal.side);
        p.rect_stroke(zc, 8.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
        for (i, kind) in ["plus", "minus", "zoom_fit"].iter().enumerate() {
            let r = Rect::from_min_size(pos2(zc.left(), zc.top() + i as f32 * 56.0), vec2(44.0, 56.0));
            let resp = ui.interact(r, ui.id().with(("gz", i)), Sense::click());
            line_icon(&p, kind, r.center(), 17.0, if resp.hovered() { pal.text } else { pal.muted });
            if i < 2 {
                p.line_segment([pos2(zc.left() + 8.0, r.bottom()), pos2(zc.right() - 8.0, r.bottom())], Stroke::new(1.0, pal.line));
            }
            if resp.clicked() {
                match i {
                    0 => self.graph.zoom = (self.graph.zoom * 1.2).min(4.0),
                    1 => self.graph.zoom = (self.graph.zoom / 1.2).max(0.3),
                    _ => {
                        self.graph.zoom = 1.0;
                        self.graph.pan = Vec2::ZERO;
                    }
                }
            }
        }
        let oh = if self.graph.options_open { 350.0 } else { 46.0 };
        self.graph_options(ui, Rect::from_min_size(pos2(canvas.right() - 296.0, canvas.top() + 20.0), vec2(276.0, oh)), counts, &pal);
    }

    fn graph_options(&mut self, ui: &mut egui::Ui, r: Rect, counts: [usize; 3], pal: &Pal) {
        let p = ui.painter().clone();
        p.rect_filled(r, 12.0, pal.side);
        p.rect_stroke(r, 12.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
        let head = Rect::from_min_size(r.min, vec2(r.width(), 46.0));
        let hr = ui.interact(head, ui.id().with("g-opt-head"), Sense::click());
        line_icon(&p, "sliders", pos2(r.left() + 30.0, head.center().y), 15.0, pal.text);
        p.text(pos2(r.left() + 54.0, head.center().y), Align2::LEFT_CENTER, "Graph options", sans(14.0), pal.text);
        line_icon(&p, if self.graph.options_open { "chevron_down" } else { "chevron_up" }, pos2(r.right() - 30.0, head.center().y), 13.0, pal.text);
        if hr.clicked() {
            self.graph.options_open = !self.graph.options_open;
        }
        if !self.graph.options_open {
            return;
        }
        // swallow clicks inside the panel so they don't reach the canvas
        let _ = ui.interact(Rect::from_min_max(pos2(r.left(), head.bottom()), r.max), ui.id().with("g-opt-body"), Sense::click());
        p.line_segment([pos2(r.left(), head.bottom()), pos2(r.right(), head.bottom())], Stroke::new(1.0, pal.line));
        let x = r.left() + 28.0;
        let mut y = head.bottom() + 24.0;
        p.text(pos2(x, y), Align2::LEFT_CENTER, "CONNECTIONS", sans(12.5), pal.muted);
        y += 32.0;
        for (i, label) in ["Structure", "Similar content", "Shared topic"].iter().enumerate() {
            let row = Rect::from_min_size(pos2(x - 4.0, y - 18.0), vec2(r.width() - 48.0, 36.0));
            let resp = ui.interact(row, ui.id().with(("g-conn", i)), Sense::click());
            let on = match i {
                0 => &mut self.graph.structure,
                1 => &mut self.graph.similar,
                _ => &mut self.graph.topic,
            };
            if resp.clicked() {
                *on = !*on;
            }
            let cb = Rect::from_center_size(pos2(x + 11.0, y), vec2(18.0, 18.0));
            if *on {
                p.rect_filled(cb, 5.0, pal.node);
                line_icon(&p, "check", cb.center(), 15.0, Color32::WHITE);
            } else {
                p.rect_stroke(cb, 5.0, Stroke::new(1.5, pal.muted), StrokeKind::Inside);
            }
            let (ls, le) = (pos2(x + 38.0, y), pos2(x + 74.0, y));
            let st = Stroke::new(2.0, pal.text);
            match i {
                0 => {
                    p.line_segment([ls, le], st);
                }
                1 => {
                    p.add(egui::Shape::dashed_line(&[ls, le], st, 6.0, 4.0));
                }
                _ => {
                    p.add(egui::Shape::dotted_line(&[ls, le], pal.text, 5.0, 1.4));
                }
            }
            p.text(pos2(x + 88.0, y), Align2::LEFT_CENTER, *label, sans(14.0), pal.text);
            p.text(pos2(r.right() - 28.0, y), Align2::RIGHT_CENTER, counts[i].to_string(), sans(14.5), pal.muted);
            y += 30.0;
        }
        y += 6.0;
        p.text(pos2(x, y), Align2::LEFT_CENTER, "Similarity cutoff", sans(14.5), pal.muted);
        p.text(pos2(r.right() - 28.0, y), Align2::RIGHT_CENTER, format!("{:.2}", self.graph.cutoff), sans(14.0), pal.text);
        y += 30.0;
        let track = Rect::from_min_max(pos2(x, y - 3.0), pos2(r.right() - 28.0, y + 3.0));
        let sresp = ui.interact(track.expand2(vec2(10.0, 14.0)), ui.id().with("g-cut"), Sense::click_and_drag());
        if let Some(pp) = sresp.interact_pointer_pos() {
            if sresp.dragged() || sresp.clicked() {
                self.graph.cutoff = (((pp.x - track.left()) / track.width()).clamp(0.0, 1.0) * 100.0).round() / 100.0;
            }
        }
        let t = self.graph.cutoff;
        p.rect_filled(track, 3.0, pal.card_line);
        p.rect_filled(Rect::from_min_max(track.min, pos2(track.left() + t * track.width(), track.bottom())), 3.0, pal.node);
        let knob = Rect::from_center_size(pos2(track.left() + t * track.width(), y), vec2(22.0, 22.0));
        p.rect_filled(knob, 7.0, pal.card_hi);
        p.rect_stroke(knob, 7.0, Stroke::new(1.0, pal.input_line), StrokeKind::Inside);
        y += 24.0;
        p.line_segment([pos2(x, y), pos2(r.right() - 28.0, y)], Stroke::new(1.0, pal.line));
        y += 28.0;
        p.text(pos2(x, y), Align2::LEFT_CENTER, "APPEARANCE", sans(12.5), pal.muted);
        y += 32.0;
        let row = Rect::from_min_size(pos2(x - 4.0, y - 18.0), vec2(r.width() - 48.0, 36.0));
        if ui.interact(row, ui.id().with("g-colour"), Sense::click()).clicked() {
            self.graph.colour_by_type = !self.graph.colour_by_type;
        }
        let cb = Rect::from_center_size(pos2(x + 11.0, y), vec2(18.0, 18.0));
        if self.graph.colour_by_type {
            p.rect_filled(cb, 5.0, pal.node);
            line_icon(&p, "check", cb.center(), 15.0, Color32::WHITE);
        } else {
            p.rect_stroke(cb, 5.0, Stroke::new(1.5, pal.muted), StrokeKind::Inside);
        }
        p.text(pos2(x + 38.0, y), Align2::LEFT_CENTER, "Colour by page type", sans(14.0), pal.text);
    }

    /// Nodes (title, topic index), page ids, edges (a, b, kind 0=structure 1=similar 2=topic, score),
    /// and whether this is the example library (fewer than 4 pages of your own).
    fn graph_data(&self) -> (Vec<(String, usize)>, Vec<u64>, Vec<(usize, usize, u8, f32)>, bool) {
        let mut keys: Vec<PageKey> = self.lib.all_pages();
        if let Some(b) = self.graph.book {
            keys.retain(|k| self.lib.shelves[k.0].notebooks[k.1].id == b);
        }
        if keys.len() < 6 && self.graph.book.is_none() {
            return example_graph(self.graph.cutoff);
        }
        let docs: Vec<search::Doc> = keys.iter().filter_map(|k| self.lib.page(*k)).map(|p| search::Doc { page_id: p.id, title: p.title.clone(), text: format!("{}\n{}", p.title, p.text_content()) }).collect();
        let topic_names = ["calculus", "algebra", "geometry", "trigonometry", "graphs", "physics", "statistics", "numbers", "waves", "vectors"];
        let concepts: Vec<Vec<&str>> = docs.iter().map(|d| search::concepts_of(&d.text).into_iter().map(|c| c.0).collect()).collect();
        let titles: Vec<(String, usize)> = docs.iter().zip(&concepts).map(|(d, c)| (d.title.clone(), c.first().and_then(|n| topic_names.iter().position(|t| t == n)).unwrap_or(0))).collect();
        let ids: Vec<u64> = docs.iter().map(|d| d.page_id).collect();
        let mut edges = vec![];
        for i in 0..keys.len() {
            for j in (i + 1)..keys.len() {
                let (a, b) = (keys[i], keys[j]);
                if a.0 == b.0 && a.1 == b.1 && a.2 == b.2 && (a.3 as i64 - b.3 as i64).abs() == 1 {
                    edges.push((i, j, 0u8, 1.0f32));
                }
            }
        }
        let embs: Vec<Vec<f32>> = docs.iter().map(|d| search::embed(&d.text)).collect();
        for i in 0..docs.len() {
            let mut sims: Vec<(usize, f32)> = (0..docs.len()).filter(|j| *j != i).map(|j| (j, search::cosine(&embs[i], &embs[j]))).filter(|s| s.1 >= self.graph.cutoff).collect();
            sims.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            for (j, s) in sims.into_iter().take(search::EDGE_NEIGHBORS) {
                let (a, b) = (i.min(j), i.max(j));
                if !edges.iter().any(|e| e.0 == a && e.1 == b && e.2 == 1) {
                    edges.push((a, b, 1, s));
                }
            }
        }
        for i in 0..docs.len() {
            for j in (i + 1)..docs.len() {
                if concepts[i].iter().any(|c| concepts[j].contains(c)) && !edges.iter().any(|e| e.0 == i && e.1 == j) {
                    edges.push((i, j, 2, 0.5));
                }
            }
        }
        (titles, ids, edges, false)
    }

    // ------------------------------------------------------------------ settings dialog

    pub fn settings_modal(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let pal = self.pal();
        let screen = ctx.content_rect();
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let w = (screen.width() - 160.0).clamp(640.0, 1100.0);
        let h = (screen.height() - 70.0).max(460.0);
        let modal = Rect::from_center_size(screen.center(), vec2(w, h));
        egui::Area::new(egui::Id::new("settings-dim")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let r = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
            if r.clicked() {
                if let Some(pp) = r.interact_pointer_pos() {
                    if !modal.contains(pp) {
                        close = true;
                    }
                }
            }
        });
        egui::Area::new(egui::Id::new("settings-modal")).order(egui::Order::Tooltip).fixed_pos(modal.min).show(ctx, |ui| {
            ui.set_min_size(modal.size());
            ui.set_max_size(modal.size());
            let p = ui.painter().clone();
            p.rect_filled(modal, 10.0, pal.modal);
            p.rect_stroke(modal, 10.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
            let nav = Rect::from_min_size(modal.min, vec2(292.0, modal.height()));
            p.rect_filled(nav, egui::CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }, pal.modal_side);
            p.line_segment([nav.right_top(), nav.right_bottom()], Stroke::new(1.0, pal.line));
            p.text(pos2(nav.left() + 28.0, nav.top() + 48.0), Align2::LEFT_CENTER, "Settings", serif(TEXT_2XL), pal.text);
            let sb = Rect::from_min_size(pos2(nav.left() + 22.0, nav.top() + 84.0), vec2(nav.width() - 44.0, 40.0));
            let mut q = std::mem::take(&mut self.settings_search);
            search_box(ui, sb, &mut q, "Search settings", &pal);
            self.settings_search = q;
            let ql = self.settings_search.to_lowercase();
            let mut y = nav.top() + 140.0;
            for (i, (group, label, icon)) in SETTINGS_SECTIONS.iter().enumerate() {
                if !ql.is_empty() && !label.to_lowercase().contains(&ql) && !group.to_lowercase().contains(&ql) {
                    continue;
                }
                if !group.is_empty() && ql.is_empty() {
                    y += 10.0;
                    p.text(pos2(nav.left() + 28.0, y + 10.0), Align2::LEFT_CENTER, *group, sans(12.5), pal.muted);
                    y += 28.0;
                }
                let rr = Rect::from_min_size(pos2(nav.left() + 14.0, y), vec2(nav.width() - 28.0, 40.0));
                let resp = ui.interact(rr, ui.id().with(("set-nav", i)), Sense::click());
                let active = self.settings_section == i;
                if active {
                    p.rect_filled(rr, 7.0, pal.sel);
                    p.rect_filled(Rect::from_min_size(pos2(nav.left() + 3.0, rr.top() + 9.0), vec2(3.0, 22.0)), 1.5, pal.accent);
                } else if resp.hovered() {
                    p.rect_filled(rr, 7.0, pal.sel.gamma_multiply(0.6));
                }
                line_icon(&p, icon, pos2(rr.left() + 22.0, rr.center().y), 17.0, if active { pal.text } else { pal.muted });
                p.text(pos2(rr.left() + 46.0, rr.center().y), Align2::LEFT_CENTER, *label, medium(15.0), if active { pal.text } else { pal.muted });
                if resp.clicked() {
                    self.settings_section = i;
                }
                y += 42.0;
            }
            let cr = Rect::from_center_size(pos2(modal.right() - 36.0, modal.top() + 36.0), vec2(32.0, 32.0));
            let cresp = ui.interact(cr, ui.id().with("set-close"), Sense::click());
            if cresp.hovered() {
                p.rect_filled(cr, 6.0, pal.sel);
            }
            line_icon(&p, "close", cr.center(), 15.0, if cresp.hovered() { pal.text } else { pal.muted });
            if cresp.clicked() {
                close = true;
            }
            let content = Rect::from_min_max(pos2(nav.right() + 72.0, modal.top() + 48.0), pos2(modal.right() - 72.0, modal.bottom() - 24.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
            egui::ScrollArea::vertical().id_salt("settings-scroll").show(&mut child, |ui| {
                ui.set_width(content.width());
                self.settings_page_v2(ui, &pal);
            });
        });
        if close {
            self.settings_open = false;
            self.dirty_save = Some(now_ms());
        }
    }

    fn settings_row(ui: &mut egui::Ui, label: &str, desc: &str, pal: &Pal, control: impl FnOnce(&mut egui::Ui)) {
        ui.add_space(22.0);
        // control first (on the right), then the label and description fill what's left
        let w = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            control(ui);
            ui.add_space(24.0);
            let rest = ui.available_width().max(160.0);
            ui.allocate_ui_with_layout(egui::vec2(rest, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(rest);
                ui.label(egui::RichText::new(label).font(semibold(16.0)).color(pal.text));
                if !desc.is_empty() {
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(desc).font(sans(14.0)).color(pal.muted));
                }
            });
        });
    }

    pub fn settings_row_pub(ui: &mut egui::Ui, label: &str, desc: &str, pal: &Pal, control: impl FnOnce(&mut egui::Ui)) {
        Self::settings_row(ui, label, desc, pal, control);
    }

    /// Keyboard shortcuts, Account and About (the other pages are in settings_ui.rs).
    pub fn settings_page_rest(&mut self, ui: &mut egui::Ui, pal: &Pal, title: &str) {
        let mut theme_changed = false;
        let mut open_teach = false;
        let mut refresh = false;
        let mut login = false;
        let mut backup = false;
        {
            let s = &mut self.lib.settings;
            match title {
                "General" => {
                    let mut h = s.handedness.clone();
                    Self::settings_row(ui, "Handedness", "Which side the notebook panel prefers, so your palm never covers it.", pal, |ui| {
                        segmented(ui, &["Right", "Left"], &mut h, pal);
                    });
                    s.handedness = h;
                }
                "Theme" => {
                    let mut t = s.theme.clone();
                    Self::settings_row(ui, "Theme", "Dark paper with light ink, or light paper with dark ink.", pal, |ui| {
                        theme_changed = segmented(ui, &["Dark", "Light"], &mut t, pal);
                    });
                    s.theme = t;
                    let mut inv = s.invert_images;
                    Self::settings_row(ui, "Invert images in dark mode", "Flip imported PDFs and pictures so white pages don't glare.", pal, |ui| {
                        toggle(ui, &mut inv, pal);
                    });
                    s.invert_images = inv;
                }
                "Paper & layout" => {
                    let mut layout = if s.page_mode { "Page".to_string() } else { "Infinite canvas".to_string() };
                    Self::settings_row(ui, "New page layout", "An endless canvas, or a bounded sheet with page edges.", pal, |ui| {
                        segmented(ui, &["Infinite canvas", "Page"], &mut layout, pal);
                    });
                    s.page_mode = layout == "Page";
                    let mut snap = s.snap_grid;
                    Self::settings_row(ui, "Snap objects to grid", "Graphs, code and shapes line up as you move them.", pal, |ui| {
                        toggle(ui, &mut snap, pal);
                    });
                    s.snap_grid = snap;
                    let mut align = s.align_text;
                    Self::settings_row(ui, "Align text to lines", "Typed text sits on the ruled lines.", pal, |ui| {
                        toggle(ui, &mut align, pal);
                    });
                    s.align_text = align;
                }
                "Pen & stylus" => {
                    let mut stab = s.stroke_stabilization;
                    Self::settings_row(ui, "Stroke stabilization", "Smooths shaky lines.", pal, |ui| {
                        ui.add(egui::Slider::new(&mut stab, 0.0..=100.0));
                    });
                    s.stroke_stabilization = stab;
                    let mut w = s.pen_width;
                    Self::settings_row(ui, "Pen width", "Default thickness of new strokes.", pal, |ui| {
                        ui.add(egui::Slider::new(&mut w, 1.0..=12.0));
                    });
                    s.pen_width = w;
                    let mut snap = s.shape_snap;
                    Self::settings_row(ui, "Hold to snap shapes", "Keep the pen still at the end of a stroke to turn it into a clean line, rectangle, triangle or ellipse.", pal, |ui| {
                        toggle(ui, &mut snap, pal);
                    });
                    s.shape_snap = snap;
                    let mut palm = s.palm_rejection;
                    Self::settings_row(ui, "Palm rejection", "Ignore touches from your hand while the pen is near.", pal, |ui| {
                        toggle(ui, &mut palm, pal);
                    });
                    s.palm_rejection = palm;
                    for (lab, field) in [("Upper button", 0), ("Lower button", 1)] {
                        let mut v = if field == 0 { s.upper_button.clone() } else { s.lower_button.clone() };
                        Self::settings_row(ui, lab, "What the pen's side button does while held.", pal, |ui| {
                            egui::ComboBox::from_id_salt(lab).selected_text(v.clone()).show_ui(ui, |ui| {
                                for o in ["Eraser", "Lasso", "Highlighter", "Nothing"] {
                                    ui.selectable_value(&mut v, o.to_string(), o);
                                }
                            });
                        });
                        if field == 0 {
                            s.upper_button = v;
                        } else {
                            s.lower_button = v;
                        }
                    }
                }
                "Gestures & touch" => {
                    for (lab, d, which) in [
                        ("Draw with finger or stylus", "Off: fingers move the page and only the pen draws.", 0),
                        ("Pinch to zoom", "Two fingers zoom the page in and out.", 1),
                        ("Scribble to erase", "Scribbling over ink erases it.", 2),
                    ] {
                        let mut v = match which {
                            0 => s.finger_draws,
                            1 => s.pinch_zoom,
                            _ => s.scribble_erase,
                        };
                        Self::settings_row(ui, lab, d, pal, |ui| {
                            toggle(ui, &mut v, pal);
                        });
                        match which {
                            0 => s.finger_draws = v,
                            1 => s.pinch_zoom = v,
                            _ => s.scribble_erase = v,
                        }
                    }
                }
                "Tutor & recognition" => {
                    let mut prov = match s.ai_provider.as_str() {
                        "claude_code" => "Claude subscription".to_string(),
                        "api_key" => "API key".to_string(),
                        _ => "On this Mac".to_string(),
                    };
                    Self::settings_row(ui, "Handwriting recognition", "Your Claude plan, through your Claude Code login, reads real handwriting best. \"On this Mac\" works offline with the built-in reader.", pal, |ui| {
                        segmented(ui, &["Claude subscription", "API key", "On this Mac"], &mut prov, pal);
                    });
                    s.ai_provider = match prov.as_str() {
                        "Claude subscription" => "claude_code".into(),
                        "API key" => "api_key".into(),
                        _ => "offline".into(),
                    };
                    if s.ai_provider == "api_key" {
                        let mut key = s.claude_key.clone();
                        Self::settings_row(ui, "API key", "From console.anthropic.com. Stored on this Mac only.", pal, |ui| {
                            ui.add(egui::TextEdit::singleline(&mut key).password(true).desired_width(260.0));
                        });
                        s.claude_key = key;
                    }
                    if s.ai_provider != "offline" {
                        let mut model = s.claude_model.clone();
                        Self::settings_row(ui, "Model", "The Claude model used for reading and tutoring.", pal, |ui| {
                            egui::ComboBox::from_id_salt("model").selected_text(model.clone()).show_ui(ui, |ui| {
                                for m in ["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5", "claude-fable-5-2"] {
                                    ui.selectable_value(&mut model, m.to_string(), m);
                                }
                            });
                        });
                        s.claude_model = model;
                    }
                    for (lab, d, which) in [
                        ("Tutor feedback", "Check each line of working a moment after you lift the pen.", 0),
                        ("Underline mistakes", "Draw a red line under a step that changes the answer.", 1),
                        ("Show checking", "A small marker while a line is being read.", 2),
                        ("Hold to ask", "Press and hold a line to ask about it.", 3),
                        ("Double-tap to ask", "Double-tap a line to ask about it.", 4),
                    ] {
                        let mut v = match which {
                            0 => s.tutor_enabled,
                            1 => s.tutor_underline_errors,
                            2 => s.tutor_show_checking,
                            3 => s.hold_to_ask,
                            _ => s.double_tap_ask,
                        };
                        Self::settings_row(ui, lab, d, pal, |ui| {
                            toggle(ui, &mut v, pal);
                        });
                        match which {
                            0 => s.tutor_enabled = v,
                            1 => s.tutor_underline_errors = v,
                            2 => s.tutor_show_checking = v,
                            3 => s.hold_to_ask = v,
                            _ => s.double_tap_ask = v,
                        }
                    }
                    Self::settings_row(ui, "Teach the on-device reader", "Write a few of your own symbols so the offline reader learns your handwriting.", pal, |ui| {
                        open_teach = ui.button("Teach…").clicked();
                    });
                }
                "Keyboard shortcuts" => {
                    for (k, d) in [("⌘ Z", "Undo"), ("⇧ ⌘ Z", "Redo"), ("⌘ D", "Duplicate selection"), ("Delete", "Delete selection"), ("⌘ + scroll / pinch", "Zoom the page"), ("Esc", "Close a dialog or finish typing")] {
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(d).font(semibold(15.5)).color(pal.text));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(k).font(egui::FontId::monospace(14.0)).color(pal.muted));
                            });
                        });
                        ui.separator();
                    }
                }
                "Account" => {
                    let st = self.claude.lock().ok().and_then(|g| g.clone());
                    let (lab, d) = match &st {
                        Some(st) if st.ready() => (st.plan_label(), format!("Signed in with Claude Code{}{}.", if st.email.is_empty() { String::new() } else { format!(" as {}", st.email) }, if st.org.is_empty() { String::new() } else { format!(" ({})", st.org) })),
                        Some(st) => ("Not connected".to_string(), st.error.clone()),
                        None => ("Checking…".to_string(), "Looking for your Claude Code login.".to_string()),
                    };
                    Self::settings_row(ui, &lab, &d, pal, |ui| {
                        login = ui.button("Sign in with Claude Code…").clicked();
                        refresh = ui.button("Refresh").clicked();
                    });
                    if let Some(st) = &st {
                        if let Some(path) = &st.cli_path {
                            Self::settings_row(ui, "Claude Code", &format!("{}  ·  {}", st.version, path), pal, |_| {});
                        }
                        if !st.expires.is_empty() {
                            Self::settings_row(ui, "Login valid until", &st.expires, pal, |_| {});
                        }
                    }
                    Self::settings_row(ui, "How OpenDerive uses it", "OpenDerive never sees your password or tokens. It runs the claude program you are already signed in to, so reading and tutoring use your Claude plan.", pal, |_| {});
                    Self::settings_row(ui, "Download backup", "Save every notebook as one file you can keep anywhere.", pal, |ui| {
                        backup = ui.button("Download backup").clicked();
                    });
                    Self::settings_row(ui, "Where your notes live", &Library::store_path().display().to_string(), pal, |_| {});
                }
                _ => {
                    Self::settings_row(ui, "Version", concat!("OpenDerive ", env!("CARGO_PKG_VERSION")), pal, |_| {});
                    Self::settings_row(ui, "Made with", "Rust and egui. Open source under the MIT licence. An unofficial rebuild inspired by Derive; not affiliated with it.", pal, |_| {});
                }
            }
        }
        if open_teach {
            self.show_teach = true;
            self.settings_open = false;
        }
        if refresh {
            self.refresh_claude_status();
        }
        if login {
            crate::claude_cli::open_login_terminal();
        }
        if backup {
            if let Some(path) = rfd::FileDialog::new().set_file_name("OpenDerive backup.json").add_filter("JSON", &["json"]).save_file() {
                if let Ok(s) = serde_json::to_string_pretty(&self.lib) {
                    match crate::export::write_staged(&path, s.as_bytes()) {
                        Ok(_) => self.toast("Backup saved"),
                        Err(e) => self.toast(format!("Backup failed: {e}")),
                    }
                }
            }
        }
        if theme_changed {
            self.lib.settings.dark = self.lib.settings.theme != "Light";
            let th = self.lib.settings.theme.clone();
            App::style(ui.ctx(), &th);
        }
    }

    pub fn refresh_claude_status(&self) {
        let slot = self.claude.clone();
        if let Ok(mut g) = slot.lock() {
            *g = None;
        }
        std::thread::spawn(move || {
            let st = crate::claude_cli::status();
            if let Ok(mut g) = slot.lock() {
                *g = Some(st);
            }
        });
    }

    // ------------------------------------------------------------------ editor chrome

    fn bar_icon(&self, ui: &mut egui::Ui, kind: &str, c: Pos2, active: bool, underline: bool, tip: &str) -> egui::Response {
        let pal = self.pal();
        let r = Rect::from_center_size(c, vec2(40.0, 40.0));
        let resp = ui.interact(r, ui.id().with(("bar", kind, c.x as i32)), Sense::click()).on_hover_text(tip);
        let p = ui.painter();
        if active {
            p.rect_filled(r, 8.0, pal.sel.gamma_multiply(1.5));
        } else if resp.hovered() {
            p.rect_filled(r, 8.0, pal.sel);
        }
        line_icon(p, kind, c, 19.0, pal.text);
        if underline {
            p.line_segment([pos2(c.x - 10.0, c.y + 17.0), pos2(c.x + 10.0, c.y + 17.0)], Stroke::new(2.5, pal.node));
        }
        resp
    }

    pub fn editor_topbar(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, pal.bg);
        p.line_segment([full.left_bottom(), full.right_bottom()], Stroke::new(1.0, pal.line));
        let cy = full.center().y;
        self.drag_strip(ui, Rect::from_min_max(pos2(full.left() + 300.0, full.top()), pos2(full.center().x - 120.0, full.bottom())));
        self.drag_strip(ui, Rect::from_min_max(pos2(full.center().x + 120.0, full.top()), pos2(full.right() - 300.0, full.bottom())));
        let mut x = full.left() + 110.0;
        if self.bar_icon(ui, "home", pos2(x, cy), false, false, "Home").clicked() {
            self.view = View::Home;
        }
        x += 48.0;
        if self.bar_icon(ui, "undo", pos2(x, cy), false, false, "Undo (⌘Z)").clicked() {
            self.do_undo();
        }
        x += 48.0;
        if self.bar_icon(ui, "redo", pos2(x, cy), false, false, "Redo (⇧⌘Z)").clicked() {
            self.do_redo();
        }
        x += 48.0;
        if self.bar_icon(ui, "pages", pos2(x, cy), false, false, "Sections and pages").clicked() {
            self.show_sidebar = !self.show_sidebar;
        }
        let cx = full.center().x;
        if self.bar_icon(ui, "text", pos2(cx - 72.0, cy), self.tool == Tool::Text, self.tool == Tool::Text, "Text").clicked() {
            self.tool = Tool::Text;
        }
        let pen_on = self.tool != Tool::Text;
        if self.bar_icon(ui, "pen", pos2(cx, cy), false, pen_on, "Pen tools").clicked() {
            if self.tool == Tool::Text {
                self.tool = Tool::Pen;
            } else {
                self.show_palette = !self.show_palette;
            }
        }
        if self.bar_icon(ui, "plus", pos2(cx + 72.0, cy), self.show_insert, false, "Insert graph, code, exam, PDF").clicked() {
            self.show_insert = !self.show_insert;
        }
        let rx = full.right() - 36.0;
        if self.bar_icon(ui, "dots", pos2(rx, cy), self.show_more, false, "More").clicked() {
            self.show_more = !self.show_more;
        }
        if self.bar_icon(ui, "sliders", pos2(rx - 54.0, cy), false, false, "Settings").clicked() {
            self.settings_open = true;
        }
        if self.bar_icon(ui, "search", pos2(rx - 108.0, cy), self.show_search, false, "Search every page").clicked() {
            self.show_search = !self.show_search;
        }
        let ton = self.lib.settings.tutor_enabled;
        if self.bar_icon(ui, "tutor", pos2(rx - 162.0, cy), ton, ton, "Tutor: catches mistakes as you write").clicked() {
            self.lib.settings.tutor_enabled = !ton;
            self.dirty_save = Some(now_ms());
        }
    }

    /// The notebook pane: book title with a switcher, sections column and pages column.
    pub fn notebook_pane(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, pal.side);
        let (s, n, c, pi) = self.cur;
        let nb_title = self.lib.shelves[s].notebooks[n].title.clone();
        let tclip = p.with_clip_rect(Rect::from_min_max(full.min, pos2(full.right() - 96.0, full.top() + 80.0)));
        tclip.text(pos2(full.left() + 24.0, full.top() + 38.0), Align2::LEFT_CENTER, &nb_title, semibold(19.0), pal.text);
        let chev = Rect::from_center_size(pos2(full.right() - 72.0, full.top() + 38.0), vec2(28.0, 28.0));
        let chresp = ui.interact(chev, ui.id().with("nb-switch"), Sense::click());
        line_icon(&p, "chevron_down", chev.center(), 13.0, pal.muted);
        let col = Rect::from_center_size(pos2(full.right() - 30.0, full.top() + 38.0), vec2(28.0, 28.0));
        let colresp = ui.interact(col, ui.id().with("nb-collapse"), Sense::click());
        line_icon(&p, "collapse", col.center(), 15.0, pal.muted);
        if colresp.clicked() {
            self.show_sidebar = false;
        }
        let mut switch: Option<(usize, usize)> = None;
        let mut new_book = false;
        let book_list: Vec<(usize, usize, String)> = self.lib.shelves.iter().enumerate().flat_map(|(si, sh)| sh.notebooks.iter().enumerate().filter(|(_, b)| !b.trashed).map(move |(ni, b)| (si, ni, b.title.clone()))).collect();
        egui::Popup::menu(&chresp).show(|ui| {
            for (si, ni, t) in &book_list {
                if ui.selectable_label(*si == s && *ni == n, t).clicked() {
                    switch = Some((*si, *ni));
                }
            }
            ui.separator();
            if ui.button("New book").clicked() {
                new_book = true;
            }
        });
        let top = full.top() + 76.0;
        p.line_segment([pos2(full.left(), top), pos2(full.right(), top)], Stroke::new(1.0, pal.line));
        let split = full.left() + (full.width() * 0.42).max(110.0);
        p.line_segment([pos2(split, top), pos2(split, full.bottom())], Stroke::new(1.0, pal.line));
        let mut y = top + 10.0;
        let mut pick_section: Option<usize> = None;
        let mut rename_section: Option<usize> = None;
        let mut delete_section: Option<usize> = None;
        let sections: Vec<String> = self.lib.shelves[s].notebooks[n].sections.iter().map(|x| x.title.clone()).collect();
        for (ci, title) in sections.iter().enumerate() {
            let rr = Rect::from_min_max(pos2(full.left() + 4.0, y), pos2(split - 4.0, y + 40.0));
            let resp = ui.interact(rr, ui.id().with(("sec", ci)), Sense::click());
            let on = ci == c;
            if on {
                p.rect_filled(rr, 4.0, pal.sel);
                p.rect_filled(Rect::from_min_size(pos2(full.left() + 8.0, rr.top() + 8.0), vec2(3.0, 24.0)), 1.0, pal.node);
            } else if resp.hovered() {
                p.rect_filled(rr, 4.0, pal.sel.gamma_multiply(0.6));
            }
            let sclip = p.with_clip_rect(Rect::from_min_max(rr.min, pos2(split - 34.0, rr.bottom())));
            sclip.text(pos2(full.left() + 22.0, rr.center().y), Align2::LEFT_CENTER, title, medium(15.0), if on { pal.text } else { pal.muted });
            let dr = Rect::from_center_size(pos2(split - 20.0, rr.center().y), vec2(20.0, 28.0));
            let dresp = ui.interact(dr, ui.id().with(("sec-dots", ci)), Sense::click());
            line_icon(&p, "vdots", dr.center(), 14.0, pal.muted);
            egui::Popup::menu(&dresp).show(|ui| {
                if ui.button("Rename").clicked() {
                    rename_section = Some(ci);
                }
                if sections.len() > 1 && ui.button("Delete section").clicked() {
                    delete_section = Some(ci);
                }
            });
            if resp.clicked() {
                pick_section = Some(ci);
            }
            y += 42.0;
        }
        let add = Rect::from_min_max(pos2(full.left() + 4.0, y + 2.0), pos2(split - 4.0, y + 42.0));
        let aresp = ui.interact(add, ui.id().with("add-sec"), Sense::click());
        line_icon(&p, "plus", pos2(full.left() + 24.0, add.center().y), 14.0, pal.muted);
        p.with_clip_rect(add).text(pos2(full.left() + 42.0, add.center().y), Align2::LEFT_CENTER, "Add section", sans(15.0), if aresp.hovered() { pal.text } else { pal.muted });
        let mut y = top + 10.0;
        let mut pick_page: Option<usize> = None;
        let mut trash_page: Option<usize> = None;
        let mut rename_page: Option<usize> = None;
        let pages: Vec<(usize, String)> = self.lib.shelves[s].notebooks[n].sections.get(c).map(|sec| sec.pages.iter().enumerate().filter(|(_, p)| !p.trashed).map(|(i, p)| (i, p.title.clone())).collect()).unwrap_or_default();
        for (idx, title) in &pages {
            let rr = Rect::from_min_max(pos2(split + 4.0, y), pos2(full.right() - 4.0, y + 40.0));
            let resp = ui.interact(rr, ui.id().with(("pg", *idx)), Sense::click());
            let on = *idx == pi;
            if on {
                p.rect_filled(rr, 4.0, pal.sel);
                p.rect_filled(Rect::from_min_size(pos2(split + 6.0, rr.top() + 8.0), vec2(3.0, 24.0)), 1.0, pal.node);
            } else if resp.hovered() {
                p.rect_filled(rr, 4.0, pal.sel.gamma_multiply(0.6));
            }
            line_icon(&p, "page", pos2(split + 26.0, rr.center().y), 14.0, pal.muted);
            let pclip = p.with_clip_rect(Rect::from_min_max(rr.min, pos2(full.right() - 32.0, rr.bottom())));
            pclip.text(pos2(split + 42.0, rr.center().y), Align2::LEFT_CENTER, title, medium(15.0), if on { pal.text } else { pal.muted });
            let dr = Rect::from_center_size(pos2(full.right() - 18.0, rr.center().y), vec2(20.0, 28.0));
            let dresp = ui.interact(dr, ui.id().with(("pg-dots", *idx)), Sense::click());
            line_icon(&p, "vdots", dr.center(), 14.0, pal.muted);
            egui::Popup::menu(&dresp).show(|ui| {
                if ui.button("Rename").clicked() {
                    rename_page = Some(*idx);
                }
                if ui.button("Move to trash").clicked() {
                    trash_page = Some(*idx);
                }
            });
            if resp.clicked() {
                pick_page = Some(*idx);
            }
            y += 42.0;
        }
        let addp = Rect::from_min_max(pos2(split + 4.0, y + 2.0), pos2(full.right() - 4.0, y + 42.0));
        let apresp = ui.interact(addp, ui.id().with("add-page"), Sense::click());
        line_icon(&p, "plus", pos2(split + 26.0, addp.center().y), 14.0, pal.muted);
        p.with_clip_rect(addp).text(pos2(split + 44.0, addp.center().y), Align2::LEFT_CENTER, "New page", sans(15.0), if apresp.hovered() { pal.text } else { pal.muted });
        if let Some((si, ni)) = switch {
            self.open_book(si, ni);
            return;
        }
        if new_book {
            let nb = Notebook::new("New book", [70, 96, 130], vec![Section { id: new_id(), title: "Notes".into(), pages: vec![Page::new("Untitled page")] }]);
            self.lib.shelves[s].notebooks.push(nb);
            let ni = self.lib.shelves[s].notebooks.len() - 1;
            self.open_page((s, ni, 0, 0));
            return;
        }
        if let Some(ci) = pick_section {
            let first = self.lib.shelves[s].notebooks[n].sections[ci].pages.iter().position(|p| !p.trashed);
            match first {
                Some(pi) => self.open_page((s, n, ci, pi)),
                None => {
                    self.lib.shelves[s].notebooks[n].sections[ci].pages.push(Page::new("Untitled page"));
                    let pi = self.lib.shelves[s].notebooks[n].sections[ci].pages.len() - 1;
                    self.open_page((s, n, ci, pi));
                }
            }
        }
        if aresp.clicked() {
            let k = self.lib.shelves[s].notebooks[n].sections.len();
            self.lib.shelves[s].notebooks[n].sections.push(Section { id: new_id(), title: format!("Section {}", k + 1), pages: vec![Page::new("Untitled page")] });
            self.open_page((s, n, k, 0));
        }
        if let Some(i) = pick_page {
            self.open_page((s, n, c, i));
        }
        if apresp.clicked() {
            self.new_page();
        }
        if let Some(i) = trash_page {
            self.trash_page((s, n, c, i));
            if i == pi {
                if let Some(next) = self.lib.shelves[s].notebooks[n].sections[c].pages.iter().position(|p| !p.trashed) {
                    self.open_page((s, n, c, next));
                } else {
                    self.view = View::Editor;
                    self.new_page();
                }
            }
        }
        if let Some(i) = rename_page {
            self.rename = Some(((s, n, c, i), self.lib.shelves[s].notebooks[n].sections[c].pages[i].title.clone()));
        }
        if let Some(ci) = rename_section {
            self.rename_section = Some((ci, self.lib.shelves[s].notebooks[n].sections[ci].title.clone()));
        }
        if let Some(ci) = delete_section {
            for p in self.lib.shelves[s].notebooks[n].sections[ci].pages.iter_mut() {
                p.trashed = true;
                p.trashed_at = now_ms();
            }
            self.dirty_save = Some(now_ms());
        }
    }

    pub fn rename_windows(&mut self, ctx: &egui::Context) {
        if let Some((k, mut t)) = self.rename.take() {
            let (mut done, mut cancel) = (false, false);
            egui::Window::new("Rename page").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.text_edit_singleline(&mut t).request_focus();
                ui.horizontal(|ui| {
                    done = ui.button("Save").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                    cancel = ui.button("Cancel").clicked();
                });
            });
            if done {
                if let Some(p) = self.lib.page_mut(k) {
                    p.title = t;
                    p.auto_title = false;
                }
                self.dirty_save = Some(now_ms());
            } else if !cancel {
                self.rename = Some((k, t));
            }
        }
        if let Some((ci, mut t)) = self.rename_section.take() {
            let (mut done, mut cancel) = (false, false);
            egui::Window::new("Rename section").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.text_edit_singleline(&mut t).request_focus();
                ui.horizontal(|ui| {
                    done = ui.button("Save").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                    cancel = ui.button("Cancel").clicked();
                });
            });
            if done {
                let (s, n, _, _) = self.cur;
                if let Some(sec) = self.lib.shelves[s].notebooks[n].sections.get_mut(ci) {
                    sec.title = t;
                }
                self.dirty_save = Some(now_ms());
            } else if !cancel {
                self.rename_section = Some((ci, t));
            }
        }
    }

    /// The floating tool palette over the page, plus the zoom badge.
    pub fn tool_palette(&mut self, ctx: &egui::Context, canvas: Rect) {
        let pal = self.pal();
        if self.show_palette {
            let w = 760.0f32.min(canvas.width() - 40.0);
            let r = Rect::from_min_size(pos2(canvas.center().x - w / 2.0, canvas.top() + 10.0), vec2(w, 60.0));
            let ink = if self.dark() { [240, 240, 240, 255] } else { [20, 20, 20, 255] };
            egui::Area::new(egui::Id::new("tool-palette")).order(egui::Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
                ui.set_min_size(r.size());
                let p = ui.painter().clone();
                p.rect_filled(r, 10.0, pal.side);
                p.rect_stroke(r, 10.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
                let presets: [(&str, PenStyle, [u8; 4]); 5] = [
                    ("pen", PenStyle::Pen, ink),
                    ("pen", PenStyle::Pen, [214, 64, 60, 255]),
                    ("pen", PenStyle::Pen, [64, 104, 220, 255]),
                    ("fountain", PenStyle::Fountain, ink),
                    ("highlighter", PenStyle::Highlighter, [250, 220, 70, 255]),
                ];
                let step = w / 15.4;
                let cy = r.center().y;
                let item = |ui: &mut egui::Ui, kind: &str, active: bool, dot: Option<Color32>, tip: &str, x: f32| -> bool {
                    let c = pos2(x, cy);
                    let rr = Rect::from_center_size(c, vec2(40.0, 40.0));
                    let resp = ui.interact(rr, ui.id().with(("pal", kind, x as i32)), Sense::click()).on_hover_text(tip);
                    if active {
                        p.rect_filled(rr, 8.0, pal.sel.gamma_multiply(1.6));
                    } else if resp.hovered() {
                        p.rect_filled(rr, 8.0, pal.sel);
                    }
                    line_icon(&p, kind, c, 19.0, pal.text);
                    if let Some(d) = dot {
                        if kind == "highlighter" {
                            p.rect_filled(Rect::from_center_size(c + vec2(11.0, 12.0), vec2(7.0, 7.0)), 1.0, d);
                        } else {
                            p.circle_filled(c + vec2(11.0, 12.0), 3.5, d);
                        }
                    }
                    resp.clicked()
                };
                let sep = |x: f32| {
                    p.line_segment([pos2(x, cy - 16.0), pos2(x, cy + 16.0)], Stroke::new(1.0, pal.line));
                };
                let mut x = r.left() + step * 0.8;
                if item(ui, "select", self.tool == Tool::Hand, None, "Select: open graphs and code, scroll", x) {
                    self.tool = Tool::Hand;
                }
                x += step;
                if item(ui, "lasso", self.tool == Tool::Lasso, None, "Lasso", x) {
                    self.tool = Tool::Lasso;
                }
                x += step * 0.6;
                sep(x);
                x += step * 0.6;
                for (kind, style, col) in presets.iter() {
                    let active = match style {
                        PenStyle::Highlighter => self.tool == Tool::Highlighter,
                        _ => self.tool == Tool::Pen && self.pen_style == *style && self.color == *col,
                    };
                    if item(ui, kind, active, Some(model_c(*col)), style.label(), x) {
                        if active {
                            self.show_pen_menu = !self.show_pen_menu;
                        }
                        self.tool = if *style == PenStyle::Highlighter { Tool::Highlighter } else { Tool::Pen };
                        if *style != PenStyle::Highlighter {
                            self.pen_style = *style;
                        }
                        self.color = *col;
                    }
                    x += step;
                }
                if item(ui, "plus", self.show_pen_menu, None, "Pen colours and widths", x) {
                    self.show_pen_menu = !self.show_pen_menu;
                }
                x += step * 0.6;
                sep(x);
                x += step * 0.6;
                if item(ui, "eraser", self.tool == Tool::Eraser, None, "Eraser", x) {
                    self.tool = Tool::Eraser;
                }
                x += step * 0.6;
                sep(x);
                x += step * 0.6;
                if item(ui, "square", self.show_insert, None, "Shapes, graphs and code", x) {
                    self.show_insert = !self.show_insert;
                }
                x += step;
                if item(ui, "space", false, None, "Page or endless canvas", x) {
                    self.lib.settings.page_mode = !self.lib.settings.page_mode;
                    self.dirty_save = Some(now_ms());
                }
                x += step;
                let snap = self.lib.settings.shape_snap;
                if item(ui, "magic", false, None, "Hold to snap shapes", x) {
                    self.lib.settings.shape_snap = !snap;
                    self.dirty_save = Some(now_ms());
                }
                if snap {
                    p.line_segment([pos2(x - 9.0, cy + 19.0), pos2(x + 9.0, cy + 19.0)], Stroke::new(2.5, pal.node));
                }
                x += step;
                if item(ui, "sliders", false, None, "Settings", x) {
                    self.settings_open = true;
                    self.settings_section = 3;
                }
            });
        }
        let zb = Rect::from_min_size(pos2(canvas.left() + 24.0, canvas.bottom() - 56.0), vec2(66.0, 34.0));
        egui::Area::new(egui::Id::new("zoom-badge")).order(egui::Order::Foreground).fixed_pos(zb.min).show(ctx, |ui| {
            let r = ui.allocate_rect(zb, Sense::click());
            let p = ui.painter();
            p.rect_filled(zb, 17.0, pal.side);
            p.rect_stroke(zb, 17.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
            p.text(zb.center(), Align2::CENTER_CENTER, format!("{:.0}%", self.zoom * 100.0), sans(14.0), pal.muted);
            if r.clicked() {
                self.zoom = 1.0;
            }
        });
    }
}

fn example_graph(cutoff: f32) -> (Vec<(String, usize)>, Vec<u64>, Vec<(usize, usize, u8, f32)>, bool) {
    let names = [
        "Velocity–time graphs",
        "Kinematics equations",
        "Projectile motion",
        "Domain and range",
        "Transformations",
        "Parabolas",
        "Cubic equations",
        "Quadratic equations",
        "Formula sheet",
        "Factorising",
        "Null factor law",
        "Completing the square",
        "Complex numbers",
        "Argand diagrams",
    ];
    let topics = [5, 5, 5, 4, 4, 4, 1, 1, 7, 1, 1, 1, 7, 7];
    let titles: Vec<(String, usize)> = names.iter().zip(topics).map(|(n, t)| (n.to_string(), t)).collect();
    let structure = [(0, 1), (1, 2), (3, 4), (4, 5), (7, 9), (7, 10), (8, 11), (11, 12), (12, 13)];
    let similar = [(2, 5, 0.55), (1, 5, 0.4), (5, 7, 0.62), (5, 11, 0.5), (6, 7, 0.48), (7, 11, 0.58), (11, 12, 0.37)];
    let topic = [(0, 2), (1, 3), (3, 5), (6, 8), (6, 9), (6, 10), (7, 8), (8, 10), (9, 10), (5, 8)];
    let mut edges = vec![];
    for (a, b) in structure {
        edges.push((a, b, 0u8, 1.0f32));
    }
    for (a, b, s) in similar {
        if s >= cutoff {
            edges.push((a, b, 1, s));
        }
    }
    for (a, b) in topic {
        edges.push((a, b, 2, 0.5));
    }
    (titles, (0..names.len() as u64).collect(), edges, true)
}
