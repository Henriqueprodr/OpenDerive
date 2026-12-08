//! The window: toolbar, library sidebar and the writing canvas. Panels live in panels.rs.

use crate::ai::{self, AiResult};
use crate::graph;
use crate::ink;
use crate::model::*;
use crate::practice;
use crate::recognize::Reader;
use crate::search;
use crate::segment;
use crate::tutor;
use crate::gestures::{pen_button_tool, scribble_targets};
use eframe::egui::{self, Color32, Pos2, Rect as ERect, Sense, Stroke, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub type PageKey = (usize, usize, usize, usize);

/// Native window appearance for an app theme.
pub fn window_theme(theme: &str) -> egui::SystemTheme {
    if matches!(theme, "dark" | "high-contrast") { egui::SystemTheme::Dark } else { egui::SystemTheme::Light }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Highlighter,
    Eraser,
    Lasso,
    Text,
    Hand,
}

pub const TUTOR_HOLD_MS: f64 = 500.0;
pub const TUTOR_HOLD_CANCEL_PX: f32 = 8.0;
pub const TUTOR_DOUBLE_TAP_GAP_MS: f64 = 300.0;
pub const TUTOR_DOUBLE_TAP_RADIUS_PX: f32 = 24.0;
pub const CHECKING_SPIN_MS: f64 = 1400.0;
pub const MAX_RECENT_COLORS: usize = 6;
pub const WIDTH_MIN: f32 = 1.0;

pub const PALETTE: [[u8; 4]; 8] = [
    [20, 20, 20, 255],
    [70, 110, 170, 255],
    [86, 112, 90, 255],
    [200, 70, 70, 255],
    [214, 160, 60, 255],
    [140, 90, 170, 255],
    [255, 222, 89, 255],
    [130, 200, 240, 255],
];

pub struct Popover {
    pub key: String,
    pub show_explanation: bool,
}

pub struct App {
    pub lib: Library,
    pub cur: PageKey,
    pub scroll: Vec2,
    pub zoom: f32,
    pub tool: Tool,
    pub pen_style: PenStyle,
    pub color: [u8; 4],
    pub recent_colors: Vec<[u8; 4]>,
    pub drawing: Option<Vec<Pt>>,
    pub shape_preview: Option<(ShapeKind, (f32, f32), (f32, f32), Option<(f32, f32)>)>,
    pub undo: Vec<Vec<Element>>,
    pub redo: Vec<Vec<Element>>,
    pub selection: Vec<u64>,
    pub lasso: Vec<Pos2>,
    pub drag_last: Option<Pos2>,
    pub editing_text: Option<u64>,
    pub graph_edit: Option<u64>,
    pub code_edit: Option<u64>,
    pub reader: Reader,
    pub tutor_dirty_at: Option<f64>,
    pub pen_down: bool,
    pub pen_up_at: f64,
    pub ai_texts: HashMap<u64, HashMap<String, String>>,
    pub ai_pending: HashMap<String, f64>,
    pub rechecks: HashMap<String, u32>,
    pub popover: Option<Popover>,
    pub hold_start: Option<(Pos2, f64)>,
    pub last_tap: Option<(Pos2, f64)>,
    pub show_sidebar: bool,
    pub show_home: bool,
    pub show_search: bool,
    pub show_settings: bool,
    pub show_related: bool,
    pub show_practice: bool,
    pub show_chat: bool,
    pub show_stats: bool,
    pub show_teach: bool,
    pub show_insert: bool,
    pub show_pen_menu: bool,
    pub show_more: bool,
    pub show_explain: bool,
    pub search_query: String,
    pub search_hits: Vec<search::Hit>,
    pub chat_input: String,
    pub chat_log: Vec<(bool, String)>,
    pub practice_counts: Vec<(String, u32)>,
    pub practice_total: Option<u32>,
    pub practice_solutions: bool,
    pub practice_topics: Vec<(String, bool)>,
    pub practice_custom: String,
    pub practice_preview: Vec<practice::Problem>,
    pub practice_busy: bool,
    pub teach_strokes: Vec<Vec<(f32, f32)>>,
    pub teach_label: String,
    pub rename: Option<(PageKey, String)>,
    pub tx: Sender<AiResult>,
    pub rx: Receiver<AiResult>,
    pub status: Option<(String, f64)>,
    pub dirty_save: Option<f64>,
    pub last_tick: f64,
    pub screenshot: Option<std::path::PathBuf>,
    pub frames: u32,
    pub shot_done: Arc<Mutex<bool>>,
    pub export_png_request: Option<std::path::PathBuf>,
    pub view: crate::shell::View,
    pub settings_open: bool,
    pub settings_section: usize,
    pub settings_search: String,
    pub nav_search: String,
    pub library_search: String,
    pub recent_search: String,
    pub trash_search: String,
    pub graph: crate::shell::GraphState,
    pub claude: Arc<Mutex<Option<crate::claude_cli::Status>>>,
    pub show_palette: bool,
    pub rename_book: Option<(usize, usize, String)>,
    pub rename_section: Option<(usize, String)>,
    pub button_tool: Option<Tool>,
    pub codex: Arc<Mutex<Option<crate::codex_cli::Status>>>,
    pub provider_confirm: Option<String>,
    pub was_focused: bool,
    pub allow_close: bool,
    pub close_failures: u32,
    pub close_prompt: bool,
    pub close_reason: String,
    pub open_file: crate::panels::OpenFileState,
}

pub fn w2s(origin: Pos2, scroll: Vec2, zoom: f32, x: f32, y: f32) -> Pos2 {
    Pos2::new(origin.x + (x - scroll.x) * zoom, origin.y + (y - scroll.y) * zoom)
}

pub fn model_c(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<std::path::PathBuf>) -> Self {
        let mut lib = if screenshot.is_some() { Library::sample() } else { Library::load() };
        if lib.shelves.is_empty() {
            lib = Library::sample();
        }
        for k in lib.all_pages() {
            if let Some(p) = lib.page_mut(k) {
                if p.title == "Rectangle perimeter" && !p.elements.iter().any(|e| matches!(e.kind, ElementKind::Stroke { .. })) {
                    p.elements.extend(tutor::demo_working(118.0, 430.0));
                }
            }
        }
        let cur = lib.all_pages().into_iter().find(|k| lib.page(*k).map(|p| p.title == "Rectangle perimeter").unwrap_or(false)).unwrap_or((0, 0, 0, 0));
        lib.settings.normalize();
        Self::style(&cc.egui_ctx, &lib.settings.theme);
        crate::shell::install_fonts(&cc.egui_ctx);
        let (tx, rx) = channel();
        let reader = Reader::new(&lib.templates);
        let mut app = App {
            lib,
            cur,
            scroll: Vec2::ZERO,
            zoom: 1.0,
            tool: Tool::Pen,
            pen_style: PenStyle::Pen,
            color: PALETTE[0],
            recent_colors: vec![],
            drawing: None,
            shape_preview: None,
            undo: vec![],
            redo: vec![],
            selection: vec![],
            lasso: vec![],
            drag_last: None,
            editing_text: None,
            graph_edit: None,
            code_edit: None,
            reader,
            tutor_dirty_at: Some(0.0),
            pen_down: false,
            pen_up_at: 0.0,
            ai_texts: HashMap::new(),
            ai_pending: HashMap::new(),
            rechecks: HashMap::new(),
            popover: None,
            hold_start: None,
            last_tap: None,
            show_sidebar: true,
            show_home: false,
            show_search: false,
            show_settings: false,
            show_related: false,
            show_practice: false,
            show_chat: false,
            show_stats: false,
            show_teach: false,
            show_insert: false,
            show_pen_menu: false,
            show_more: false,
            show_explain: false,
            search_query: String::new(),
            search_hits: vec![],
            chat_input: String::new(),
            chat_log: vec![],
            practice_counts: practice::QUESTION_TYPES.iter().map(|(k, _)| (k.to_string(), if *k == "short-answer" { 3 } else { 0 })).collect(),
            practice_total: None,
            practice_solutions: true,
            practice_topics: vec![],
            practice_custom: String::new(),
            practice_preview: vec![],
            practice_busy: false,
            teach_strokes: vec![],
            teach_label: String::new(),
            rename: None,
            tx,
            rx,
            status: None,
            dirty_save: None,
            last_tick: now_ms(),
            screenshot,
            frames: 0,
            shot_done: Arc::new(Mutex::new(false)),
            export_png_request: None,
            view: crate::shell::View::Home,
            settings_open: false,
            settings_section: 0,
            settings_search: String::new(),
            nav_search: String::new(),
            library_search: String::new(),
            recent_search: String::new(),
            trash_search: String::new(),
            graph: crate::shell::GraphState::default(),
            claude: Arc::new(Mutex::new(None)),
            show_palette: true,
            rename_book: None,
            rename_section: None,
            button_tool: None,
            allow_close: false,
            close_failures: 0,
            close_prompt: false,
            close_reason: String::new(),
            open_file: Default::default(),
            codex: Arc::new(Mutex::new(None)),
            provider_confirm: None,
            was_focused: true,
        };
        if app.screenshot.is_none() {
            app.purge_trash();
            app.refresh_claude_status();
            app.refresh_codex_status();
        } else {
            if let Ok(mut g) = app.claude.lock() {
                *g = Some(crate::claude_cli::Status { cli_path: Some("claude".into()), logged_in: true, auth_method: "claude.ai".into(), ..Default::default() });
            }
            if let Ok(mut c) = app.codex.lock() {
                *c = Some(crate::codex_cli::Status { cli_path: Some("codex".into()), logged_in: true, method: "ChatGPT".into(), ..Default::default() });
            }
        }
        if app.screenshot.is_some() {
            if let Some(title) = crate::model::env_var("SHOT_PAGE") {
                if let Some(k) = app.lib.all_pages().into_iter().find(|k| app.lib.page(*k).map(|p| p.title == title).unwrap_or(false)) {
                    app.open_page(k);
                }
            }
            match crate::model::env_var("SHOT_VIEW").unwrap_or_default().as_str() {
                "editor" => { let k = app.cur; app.open_page(k); }
                "library" => app.view = crate::shell::View::Library,
                "recent" => app.view = crate::shell::View::Recent,
                "graph" => app.view = crate::shell::View::Graph,
                "trash" => {
                    app.view = crate::shell::View::Trash;
                    if let Some(k) = app.lib.all_pages().last().cloned() { app.trash_page(k); }
                }
                "settings" => app.settings_open = true,
                "settings-tutor" => {
                    app.settings_open = true;
                    app.settings_section = 5;
                }
                "settings-theme" => {
                    app.settings_open = true;
                    app.settings_section = 1;
                }
                "settings-pen" => {
                    app.settings_open = true;
                    app.settings_section = 3;
                }
                "settings-account" => {
                    app.settings_open = true;
                    app.settings_section = 7;
                }
                "settings-connections" => {
                    app.settings_open = true;
                    app.settings_section = 8;
                }
                _ => {}
            }
        }
        app.run_tutor();
        app
    }

    /// Claude is usable: the subscription through a signed-in Claude Code, or an API key.
    pub fn ai_ready(&self) -> bool {
        if self.screenshot.is_some() {
            return false;
        }
        match self.lib.settings.ai_provider.as_str() {
            "claude_code" => self.claude.lock().ok().and_then(|g| g.as_ref().map(|s| s.ready())).unwrap_or(false),
            "chatgpt" => self.codex.lock().ok().and_then(|g| g.as_ref().map(|s| s.ready())).unwrap_or(false),
            "api_key" => !self.lib.settings.claude_key.trim().is_empty(),
            _ => false,
        }
    }

    pub fn ai_cfg(&self) -> ai::Cfg {
        let model = if self.lib.settings.ai_provider == "chatgpt" { self.lib.settings.codex_model.clone() } else { self.lib.settings.claude_model.clone() };
        ai::Cfg { provider: self.lib.settings.ai_provider.clone(), key: self.lib.settings.claude_key.clone(), model }
    }

    /// egui visuals for one of the four themes (light, dark, sepia, high-contrast): the
    /// surfaces, text and accent come from the theme's palette (see shell::pal_for).
    pub fn style(ctx: &egui::Context, theme: &str) {
        let pal = crate::shell::pal_for(theme);
        let dark = matches!(theme, "dark" | "high-contrast");
        let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.window_corner_radius = egui::CornerRadius::same(12);
        v.panel_fill = pal.page;
        v.window_fill = pal.modal;
        v.extreme_bg_color = pal.input;
        v.faint_bg_color = pal.card_hi;
        v.override_text_color = Some(pal.text);
        v.selection.bg_fill = pal.accent;
        v.selection.stroke = egui::Stroke::new(1.0, pal.accent_text);
        v.hyperlink_color = pal.accent;
        v.window_stroke = egui::Stroke::new(1.0, pal.line);
        // Buttons and drop-downs: a fill the same as the surface behind it, a
        // thin 1 pt outline, 8 pt corners, bright text and roomy padding.
        let (fill, hover_fill, press_fill, line, hover_line, text) = (pal.modal, pal.card_hi, pal.sel, pal.card_line, pal.input_line, pal.text);
        let r = egui::CornerRadius::same(8);
        for (w, f, l) in [(&mut v.widgets.inactive, fill, line), (&mut v.widgets.hovered, hover_fill, hover_line), (&mut v.widgets.active, press_fill, hover_line), (&mut v.widgets.open, hover_fill, hover_line)] {
            w.weak_bg_fill = f;
            w.bg_fill = f;
            w.bg_stroke = egui::Stroke::new(1.0, l);
            w.fg_stroke = egui::Stroke::new(1.5, text);
            w.corner_radius = r;
            w.expansion = 0.0;
        }
        // slider rails and checkbox boxes use bg_fill; buttons use weak_bg_fill
        v.widgets.inactive.bg_fill = pal.card_line;
        v.widgets.hovered.bg_fill = pal.input_line;
        v.slider_trailing_fill = true;
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, pal.line);
        v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, pal.text);
        // pin egui to OpenDerive's own theme so the system light/dark setting can't swap the widgets
        let t = if dark { egui::Theme::Dark } else { egui::Theme::Light };
        ctx.set_theme(t);
        // The native window follows the app theme, so the title bar and window buttons match.
        // Sepia and Light map to the light window appearance, Dark and High contrast to dark.
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(window_theme(theme)));
        ctx.set_visuals_of(t, v);
        ctx.all_styles_mut(|s| {
            s.spacing.button_padding = egui::vec2(16.0, 9.0);
            s.spacing.interact_size.y = 38.0;
            s.spacing.combo_width = 220.0;
            s.text_styles.insert(egui::TextStyle::Button, egui::FontId::new(15.0, egui::FontFamily::Name("semibold".into())));
        });
    }

    pub fn dark(&self) -> bool {
        self.lib.settings.dark
    }

    pub fn ink_col(&self) -> Color32 {
        self.pal().ink
    }

    pub fn page(&self) -> &Page {
        self.lib.page(self.cur).expect("current page")
    }

    pub fn page_mut(&mut self) -> &mut Page {
        self.lib.page_mut(self.cur).expect("current page")
    }

    pub fn toast(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), now_ms()));
    }

    pub fn mark_changed(&mut self) {
        self.dirty_save = Some(now_ms());
        self.page_mut().modified = now_ms();
    }

    pub fn snapshot(&mut self) {
        let els = self.page().elements.clone();
        self.undo.push(els);
        if self.undo.len() > MAX_HISTORY_SIZE {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn do_undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            let cur = std::mem::replace(&mut self.page_mut().elements, prev);
            self.redo.push(cur);
            self.after_ink_change();
        }
    }

    pub fn do_redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            let cur = std::mem::replace(&mut self.page_mut().elements, next);
            self.undo.push(cur);
            self.after_ink_change();
        }
    }

    pub fn after_ink_change(&mut self) {
        self.mark_changed();
        self.tutor_dirty_at = Some(now_ms());
    }

    pub fn open_page(&mut self, k: PageKey) {
        if self.lib.page(k).is_none() {
            return;
        }
        self.cur = k;
        self.scroll = Vec2::ZERO;
        self.undo.clear();
        self.redo.clear();
        self.selection.clear();
        self.popover = None;
        self.editing_text = None;
        self.graph_edit = None;
        self.code_edit = None;
        self.show_home = false;
        self.view = crate::shell::View::Editor;
        let t = now_ms();
        if let Some(p) = self.lib.page_mut(k) {
            p.opened = t;
        }
        self.lib.shelves[k.0].notebooks[k.1].opened = t;
        self.dirty_save = Some(t);
        self.tutor_dirty_at = Some(0.0);
    }

    pub fn new_page(&mut self) {
        let (s, n, c, _) = self.cur;
        let sec = &mut self.lib.shelves[s].notebooks[n].sections[c];
        let mut page = Page::new("Untitled page");
        page.paper = self.lib.settings.default_background; // Settings → Paper & layout → Background
        sec.pages.push(page);
        let idx = sec.pages.len() - 1;
        self.open_page((s, n, c, idx));
        self.mark_changed();
    }

    // ------------------------------------------------------------------ tutor

    pub fn run_tutor(&mut self) {
        // Handwriting recognition off (Settings → Tutor & recognition): nothing is read or judged
        if !self.lib.settings.conversion_enabled {
            if let Some(p) = self.lib.page_mut(self.cur) {
                p.verdicts.clear();
            }
            return;
        }
        let page_id = self.page().id;
        let ai = self.ai_texts.get(&page_id).cloned().unwrap_or_default();
        let (verdicts, texts) = tutor::analyse_page(self.page(), &self.reader, &ai);
        let old: HashSet<String> = self.page().verdicts.iter().filter(|v| v.correct == Some(false)).map(|v| v.group_key.clone()).collect();
        if self.screenshot.is_none() {
            for v in &verdicts {
                if v.correct == Some(false) && !old.contains(&v.group_key) {
                    self.lib.mistakes.push(MistakeLog { at: now_ms(), page_id, domain: v.domain.clone(), code: v.code.clone() });
                }
            }
        }
        if self.ai_ready() && self.lib.settings.tutor_enabled {
            let regions = segment::segment(&self.page().elements);
            let mut context = vec![];
            for r in &regions {
                let key = r.key();
                if !ai.contains_key(&key) && !self.ai_pending.contains_key(&key) {
                    let n = self.rechecks.entry(key.clone()).or_insert(0);
                    if *n < tutor::MAX_RECHECKS_PER_GROUP {
                        *n += 1;
                        let strokes = tutor::region_strokes(self.page(), r);
                        let png = crate::export::rasterize_ink(&strokes, &r.bounds, 3.0);
                        self.ai_pending.insert(key.clone(), now_ms());
                        ai::recognize(self.tx.clone(), self.ai_cfg(), page_id, key.clone(), png, context.clone());
                    }
                }
                if let Some(t) = texts.get(&key) {
                    context.push(t.clone());
                }
            }
        }
        let p = self.page_mut();
        p.verdicts = verdicts;
        p.recognized = texts;
        self.maybe_auto_title();
    }

    fn maybe_auto_title(&mut self) {
        let p = self.page();
        if !p.auto_title || p.title != "Untitled page" {
            return;
        }
        let text = p.text_content();
        let body: String = text.lines().skip(1).collect::<Vec<_>>().join("\n");
        if body.trim().len() < 6 {
            return;
        }
        if self.ai_ready() {
            let sec = self.lib.shelves[self.cur.0].notebooks[self.cur.1].sections[self.cur.2].title.clone();
            ai::auto_title(self.tx.clone(), self.ai_cfg(), p.id, body, sec);
            self.page_mut().auto_title = false;
        } else if let Some(t) = ai::offline_title(&body) {
            let p = self.page_mut();
            p.title = t;
            p.auto_title = false;
        }
    }

    pub fn poll_ai(&mut self) {
        while let Ok(r) = self.rx.try_recv() {
            match r {
                AiResult::Recognized { page_id, group_key, value } => {
                    self.ai_pending.remove(&group_key);
                    let text = value["transcription"].as_str().or(value["latex"].as_str()).unwrap_or("").to_string();
                    self.ai_texts.entry(page_id).or_default().insert(group_key.clone(), text);
                    if let Some(k) = self.lib.find_page(page_id) {
                        self.run_tutor_for(k);
                        if let Some(p) = self.lib.page_mut(k) {
                            if let Some(v) = p.verdicts.iter_mut().find(|v| v.group_key == group_key) {
                                let correct = value["correct"].as_bool();
                                let (d, n) = tutor::coerce(value["domain"].as_str().unwrap_or("other"), value["error_nature"].as_str(), correct);
                                v.correct = correct;
                                v.domain = d.clone();
                                v.error_nature = n.clone();
                                v.code = tutor::derive_code(correct, &d, n.as_deref());
                                v.hint = value["hint"].as_str().map(|s| s.to_string());
                                v.explanation = value["explanation"].as_str().map(|s| s.to_string());
                                if let Some(l) = value["latex"].as_str() {
                                    v.latex = l.to_string();
                                }
                                v.source = "claude".into();
                            }
                        }
                    }
                }
                AiResult::Chat { text } => self.chat_log.push((false, text)),
                AiResult::Practice { problems } => {
                    self.practice_busy = false;
                    self.practice_preview = problems;
                }
                AiResult::Title { page_id, title } => {
                    if let Some(k) = self.lib.find_page(page_id) {
                        if let Some(p) = self.lib.page_mut(k) {
                            p.title = title;
                        }
                    }
                }
                AiResult::Error(e) => {
                    self.practice_busy = false;
                    self.ai_pending.clear();
                    self.toast(e);
                }
            }
        }
    }

    fn run_tutor_for(&mut self, k: PageKey) {
        let save = self.cur;
        self.cur = k;
        self.run_tutor();
        self.cur = save;
    }

    // ------------------------------------------------------------------ toolbar

    fn icon(&self, ui: &mut egui::Ui, kind: &str, active: bool, tip: &str) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0, 38.0), Sense::click());
        let p = ui.painter();
        let ink = self.ink_col();
        if active {
            p.rect_filled(rect.shrink(2.0), 8.0, if self.dark() { Color32::from_gray(60) } else { Color32::from_rgb(226, 230, 228) });
        } else if resp.hovered() {
            p.rect_filled(rect.shrink(2.0), 8.0, if self.dark() { Color32::from_gray(50) } else { Color32::from_gray(242) });
        }
        let c = rect.center();
        let st = Stroke::new(1.5, ink);
        let l = |a: (f32, f32), b: (f32, f32)| {
            p.line_segment([c + Vec2::new(a.0, a.1), c + Vec2::new(b.0, b.1)], st);
        };
        match kind {
            "home" => {
                p.line(vec![c + Vec2::new(-7.0, -1.0), c + Vec2::new(0.0, -7.0), c + Vec2::new(7.0, -1.0)], st);
                p.line(vec![c + Vec2::new(-5.5, -2.0), c + Vec2::new(-5.5, 7.0), c + Vec2::new(5.5, 7.0), c + Vec2::new(5.5, -2.0)], st);
                l((-1.5, 7.0), (-1.5, 2.5));
                l((-1.5, 2.5), (1.5, 2.5));
                l((1.5, 2.5), (1.5, 7.0));
            }
            "sidebar" => {
                p.rect_stroke(ERect::from_center_size(c, Vec2::new(16.0, 13.0)), 2.0, st, egui::StrokeKind::Middle);
                l((-3.0, -6.5), (-3.0, 6.5));
            }
            "undo" | "redo" => {
                let s = if kind == "undo" { -1.0 } else { 1.0 };
                let col = if (kind == "redo" && self.redo.is_empty()) || (kind == "undo" && self.undo.is_empty()) { ink.gamma_multiply(0.35) } else { ink };
                let pts: Vec<Pos2> = (0..=14)
                    .map(|i| {
                        let a = -2.6 + i as f32 / 14.0 * 4.6;
                        c + Vec2::new(-s * 6.0 * a.cos(), 6.0 * a.sin())
                    })
                    .collect();
                let start = pts[0];
                p.line(pts, Stroke::new(1.5, col));
                p.line(vec![start + Vec2::new(-s * 1.0, -5.0), start, start + Vec2::new(s * 4.5, -1.5)], Stroke::new(1.5, col));
            }
            "plus" => {
                l((-7.0, 0.0), (7.0, 0.0));
                l((0.0, -7.0), (0.0, 7.0));
            }
            "text" => {
                p.text(c, egui::Align2::CENTER_CENTER, "T", egui::FontId::proportional(17.0), ink);
            }
            "pen" => {
                p.line(vec![c + Vec2::new(-6.0, 6.0), c + Vec2::new(-5.0, 2.0), c + Vec2::new(3.0, -6.0), c + Vec2::new(6.0, -3.0), c + Vec2::new(-2.0, 5.0), c + Vec2::new(-6.0, 6.0)], st);
                let col = model_c(self.color);
                for i in 0..4 {
                    p.line_segment([c + Vec2::new(-7.0 + i as f32 * 4.0, 13.0), c + Vec2::new(-5.0 + i as f32 * 4.0, 13.0)], Stroke::new(2.0, col));
                }
            }
            "highlighter" => {
                p.rect_stroke(ERect::from_center_size(c + Vec2::new(0.0, -1.0), Vec2::new(8.0, 12.0)), 1.0, st, egui::StrokeKind::Middle);
                p.rect_filled(ERect::from_center_size(c + Vec2::new(0.0, 8.0), Vec2::new(14.0, 3.0)), 1.0, Color32::from_rgb(250, 220, 90));
            }
            "eraser" => {
                p.line(vec![c + Vec2::new(-7.0, 3.0), c + Vec2::new(1.0, -5.0), c + Vec2::new(7.0, 1.0), c + Vec2::new(1.0, 7.0), c + Vec2::new(-3.0, 7.0), c + Vec2::new(-7.0, 3.0)], st);
                l((-3.0, -1.0), (3.0, 5.0));
            }
            "lasso" => {
                let pts: Vec<Pos2> = (0..=20)
                    .map(|i| {
                        let a = i as f32 / 20.0 * 5.6;
                        c + Vec2::new(7.0 * a.cos(), 4.5 * a.sin() - 1.5)
                    })
                    .collect();
                p.line(pts, Stroke::new(1.5, ink));
                l((5.0, 2.0), (2.0, 7.0));
            }
            "hand" => {
                for i in 0..4 {
                    let x = -4.5 + i as f32 * 3.0;
                    l((x, -6.0 + (i as f32 - 1.5).abs()), (x, 2.0));
                }
                p.line(vec![c + Vec2::new(-6.0, 1.0), c + Vec2::new(-4.0, 7.0), c + Vec2::new(5.0, 7.0), c + Vec2::new(5.0, 0.0)], st);
            }
            "tutor" => {
                let on = self.lib.settings.tutor_enabled;
                let col = if on { ink } else { ink.gamma_multiply(0.45) };
                let st = Stroke::new(1.5, col);
                p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-9.0, -2.0), c + Vec2::new(0.0, -7.0), c + Vec2::new(9.0, -2.0), c + Vec2::new(0.0, 3.0)], if on { col } else { Color32::TRANSPARENT }, st));
                p.line(vec![c + Vec2::new(-5.0, 0.5), c + Vec2::new(-5.0, 5.0), c + Vec2::new(0.0, 7.0), c + Vec2::new(5.0, 5.0), c + Vec2::new(5.0, 0.5)], st);
            }
            "search" => {
                p.circle_stroke(c + Vec2::new(-2.0, -2.0), 5.5, st);
                l((2.0, 2.0), (7.0, 7.0));
            }
            "settings" => {
                l((-7.0, -3.0), (7.0, -3.0));
                l((-7.0, 3.0), (7.0, 3.0));
                let fill = if self.dark() { Color32::from_rgb(28, 30, 32) } else { Color32::WHITE };
                p.circle_filled(c + Vec2::new(3.0, -3.0), 2.5, fill);
                p.circle_stroke(c + Vec2::new(3.0, -3.0), 2.5, st);
                p.circle_filled(c + Vec2::new(-3.0, 3.0), 2.5, fill);
                p.circle_stroke(c + Vec2::new(-3.0, 3.0), 2.5, st);
            }
            "more" => {
                for i in -1..=1 {
                    p.circle_filled(c + Vec2::new(i as f32 * 5.0, 0.0), 1.3, ink);
                }
            }
            _ => {}
        }
        resp.on_hover_text(tip)
    }

    pub fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if self.icon(ui, "home", self.show_home, "Home").clicked() {
                self.show_home = !self.show_home;
            }
            if self.icon(ui, "sidebar", self.show_sidebar, "Notebooks").clicked() {
                self.show_sidebar = !self.show_sidebar;
            }
            if self.icon(ui, "undo", false, "Undo (⌘Z)").clicked() {
                self.do_undo();
            }
            if self.icon(ui, "redo", false, "Redo (⇧⌘Z)").clicked() {
                self.do_redo();
            }
            if self.icon(ui, "plus", false, "New page").clicked() {
                self.new_page();
            }
            let avail = ui.available_width();
            ui.add_space((avail / 2.0 - 250.0).max(8.0));
            if self.icon(ui, "text", self.tool == Tool::Text, "Text").clicked() {
                self.tool = Tool::Text;
            }
            let pen_kind = if self.tool == Tool::Highlighter { "highlighter" } else { "pen" };
            if self.icon(ui, pen_kind, matches!(self.tool, Tool::Pen | Tool::Highlighter), "Pen — click again for pens and colours").clicked() {
                if matches!(self.tool, Tool::Pen | Tool::Highlighter) {
                    self.show_pen_menu = !self.show_pen_menu;
                } else {
                    self.tool = Tool::Pen;
                }
            }
            if self.icon(ui, "eraser", self.tool == Tool::Eraser, "Eraser").clicked() {
                self.tool = Tool::Eraser;
            }
            if self.icon(ui, "lasso", self.tool == Tool::Lasso, "Lasso select").clicked() {
                self.tool = Tool::Lasso;
            }
            if self.icon(ui, "hand", self.tool == Tool::Hand, "Hand: scroll, open graphs and code").clicked() {
                self.tool = Tool::Hand;
            }
            if self.icon(ui, "plus", self.show_insert, "Insert graph, code, exam, PDF").clicked() {
                self.show_insert = !self.show_insert;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                if self.icon(ui, "more", self.show_more, "More").clicked() {
                    self.show_more = !self.show_more;
                }
                if self.icon(ui, "settings", self.show_settings, "Settings").clicked() {
                    self.show_settings = !self.show_settings;
                }
                if self.icon(ui, "search", self.show_search, "Search every page").clicked() {
                    self.show_search = !self.show_search;
                }
                if self.icon(ui, "tutor", self.lib.settings.tutor_enabled, "Tutor: catches mistakes as you write").clicked() {
                    self.lib.settings.tutor_enabled = !self.lib.settings.tutor_enabled;
                    self.dirty_save = Some(now_ms());
                }
            });
        });
    }

    pub fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        let mut open: Option<PageKey> = None;
        let mut add_page: Option<(usize, usize, usize)> = None;
        let mut add_section: Option<(usize, usize)> = None;
        let mut trash: Option<PageKey> = None;
        let mut start_rename: Option<PageKey> = None;
        let cur = self.cur;
        egui::ScrollArea::vertical().max_height(ui.available_height() - 40.0).show(ui, |ui| {
            for (si, shelf) in self.lib.shelves.iter().enumerate() {
                ui.label(egui::RichText::new(&shelf.title).small().weak());
                for (ni, nb) in shelf.notebooks.iter().enumerate() {
                    let id = ui.make_persistent_id(("nb", nb.id));
                    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, ni == cur.1 && si == cur.0)
                        .show_header(ui, |ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
                            ui.painter().rect_filled(r, 2.0, graph::c3(nb.color));
                            ui.label(egui::RichText::new(&nb.title).strong());
                        })
                        .body(|ui| {
                            for (ci, sec) in nb.sections.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(&sec.title).small().color(Color32::from_rgb(86, 112, 90)));
                                    if ui.small_button("+").on_hover_text("New page in this section").clicked() {
                                        add_page = Some((si, ni, ci));
                                    }
                                });
                                for (pi, pg) in sec.pages.iter().enumerate() {
                                    if pg.trashed {
                                        continue;
                                    }
                                    let k = (si, ni, ci, pi);
                                    let r = ui.selectable_label(k == cur, format!("  {}", pg.title));
                                    if r.clicked() {
                                        open = Some(k);
                                    }
                                    r.context_menu(|ui| {
                                        if ui.button("Rename").clicked() {
                                            start_rename = Some(k);
                                            ui.close();
                                        }
                                        if ui.button("Move to trash").clicked() {
                                            trash = Some(k);
                                            ui.close();
                                        }
                                    });
                                }
                            }
                            if ui.small_button("+ Section").clicked() {
                                add_section = Some((si, ni));
                            }
                        });
                }
            }
        });
        if ui.button("+ Notebook").clicked() {
            let colors = [[86, 112, 90], [70, 110, 170], [190, 120, 80], [140, 90, 170]];
            let n = self.lib.shelves[0].notebooks.len();
            self.lib.shelves[0].notebooks.push(Notebook::new(&format!("Notebook {}", n + 1), colors[n % 4], vec![Section { id: new_id(), title: "Section 1".into(), pages: vec![Page::new("Untitled page")] }]));
            self.dirty_save = Some(now_ms());
        }
        if let Some(k) = open {
            self.open_page(k);
        }
        if let Some((s, n, c)) = add_page {
            self.lib.shelves[s].notebooks[n].sections[c].pages.push(Page::new("Untitled page"));
            let idx = self.lib.shelves[s].notebooks[n].sections[c].pages.len() - 1;
            self.open_page((s, n, c, idx));
            self.dirty_save = Some(now_ms());
        }
        if let Some((s, n)) = add_section {
            let nsec = self.lib.shelves[s].notebooks[n].sections.len();
            self.lib.shelves[s].notebooks[n].sections.push(Section { id: new_id(), title: format!("Section {}", nsec + 1), pages: vec![Page::new("Untitled page")] });
            self.dirty_save = Some(now_ms());
        }
        if let Some(k) = trash {
            if self.lib.all_pages().len() > 1 {
                if let Some(p) = self.lib.page_mut(k) {
                    p.trashed = true;
                }
                if k == self.cur {
                    let first = self.lib.all_pages()[0];
                    self.open_page(first);
                }
                self.dirty_save = Some(now_ms());
            }
        }
        if let Some(k) = start_rename {
            let t = self.lib.page(k).map(|p| p.title.clone()).unwrap_or_default();
            self.rename = Some((k, t));
        }
    }

    // ------------------------------------------------------------------ drawing

    /// (page, ruling, margin) from the theme's `--canvas-page`, `--canvas-rule`, `--canvas-rule-strong`.
    fn paper_colors(&self) -> (Color32, Color32, Color32) {
        let p = self.pal();
        (p.page, p.rule, p.margin)
    }

    fn draw_stroke(&self, p: &egui::Painter, origin: Pos2, pts: &[Pt], style: PenStyle, color: [u8; 4], width: f32) {
        let z = self.zoom;
        let mut col = model_c(color);
        // the default (near-black) ink follows the theme's ink colour
        if color[0] < 60 && color[1] < 60 && color[2] < 60 {
            col = self.pal().ink;
        }
        if style == PenStyle::Highlighter {
            col = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 90);
            let line: Vec<Pos2> = pts.iter().map(|q| w2s(origin, self.scroll, z, q.x, q.y)).collect();
            p.add(egui::Shape::line(line, Stroke::new(width * z * 6.0, col)));
            return;
        }
        if pts.len() == 1 {
            p.circle_filled(w2s(origin, self.scroll, z, pts[0].x, pts[0].y), width * z * 0.5, col);
            return;
        }
        let o = ink::ink_options(style, width, ink::has_real_pressure(pts));
        let edges = ink::outline(pts, &o);
        if edges.len() < 2 {
            return;
        }
        let mut mesh = egui::Mesh::default();
        for e in &edges {
            mesh.colored_vertex(w2s(origin, self.scroll, z, e.0, e.1), col);
            mesh.colored_vertex(w2s(origin, self.scroll, z, e.2, e.3), col);
        }
        for i in 0..(edges.len() as u32 - 1) {
            let a = i * 2;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
        p.add(egui::Shape::mesh(mesh));
        for (i, e) in edges.iter().enumerate() {
            if i == 0 || i == edges.len() - 1 || i % 2 == 0 {
                let c = w2s(origin, self.scroll, z, (e.0 + e.2) * 0.5, (e.1 + e.3) * 0.5);
                p.circle_filled(c, ink::radius_of(e) * z, col);
            }
        }
    }

    fn draw_element(&self, p: &egui::Painter, origin: Pos2, el: &Element, ui: &egui::Ui) {
        let z = self.zoom;
        let ink = self.ink_col();
        let b = el.bounds();
        let srect = ERect::from_min_max(w2s(origin, self.scroll, z, b.x, b.y), w2s(origin, self.scroll, z, b.right(), b.bottom()));
        if !p.clip_rect().expand(40.0).intersects(srect) {
            return;
        }
        match &el.kind {
            ElementKind::Stroke { pts, style, color, width } => self.draw_stroke(p, origin, pts, *style, *color, *width),
            ElementKind::Shape { kind, a, b, c, color, width } => {
                let mut col = model_c(*color);
                if self.dark() && color[0] < 60 {
                    col = Color32::from_gray(232);
                }
                let st = Stroke::new(width * z, col);
                let pa = w2s(origin, self.scroll, z, a.0, a.1);
                let pb = w2s(origin, self.scroll, z, b.0, b.1);
                match kind {
                    ShapeKind::Line => {
                        p.line_segment([pa, pb], st);
                    }
                    ShapeKind::Arrow => p.arrow(pa, pb - pa, st),
                    ShapeKind::Rect => {
                        p.rect_stroke(ERect::from_two_pos(pa, pb), 0.0, st, egui::StrokeKind::Middle);
                    }
                    ShapeKind::Ellipse => {
                        let r = ERect::from_two_pos(pa, pb);
                        let pts: Vec<Pos2> = (0..=64)
                            .map(|i| {
                                let t = i as f32 / 64.0 * std::f32::consts::TAU;
                                r.center() + Vec2::new(r.width() * 0.5 * t.cos(), r.height() * 0.5 * t.sin())
                            })
                            .collect();
                        p.line(pts, st);
                    }
                    ShapeKind::Triangle => {
                        let pc = c.map(|c| w2s(origin, self.scroll, z, c.0, c.1)).unwrap_or(pb);
                        p.add(egui::Shape::closed_line(vec![pa, pb, pc], st));
                    }
                }
            }
            ElementKind::Text { text, size, color, width } => {
                if self.editing_text == Some(el.id) {
                    return;
                }
                let mut col = model_c(*color);
                if self.dark() && color[0] < 120 && color[1] < 120 && color[2] < 120 {
                    col = Color32::from_gray(225);
                }
                let g = p.layout(text.clone(), egui::FontId::proportional(size * z), col, width * z);
                p.galley(w2s(origin, self.scroll, z, el.x, el.y), g, col);
            }
            ElementKind::Graph { exprs, tables, w, h, three_d, yaw, pitch, xmin, xmax, ymin, ymax } => {
                let r = ERect::from_min_size(w2s(origin, self.scroll, z, el.x, el.y), Vec2::new(w * z, h * z));
                if self.graph_edit == Some(el.id) {
                    p.rect_stroke(r.expand(3.0), 6.0, Stroke::new(1.5, Color32::from_rgb(86, 112, 90)), egui::StrokeKind::Outside);
                }
                let faint = if self.dark() { Color32::from_gray(55) } else { Color32::from_gray(232) };
                if *three_d {
                    let surfs: Vec<(crate::cas::Ex, Color32)> = exprs
                        .iter()
                        .filter(|e| e.visible)
                        .filter_map(|e| match graph::classify(&e.text) {
                            graph::Plot::Surface(x) => Some((x, graph::c3(e.color))),
                            _ => None,
                        })
                        .collect();
                    graph::draw_3d(p, r, &surfs, (*xmin, *xmax, *ymin, *ymax), *yaw, *pitch, ink);
                } else {
                    let view = graph::View { xmin: *xmin, xmax: *xmax, ymin: *ymin, ymax: *ymax, rect: r };
                    let mut plots: Vec<(graph::Plot, Color32)> = exprs.iter().filter(|e| e.visible).map(|e| (graph::classify(&e.text), graph::c3(e.color))).collect();
                    let mut fits = vec![];
                    for t in tables {
                        let pts: Vec<(f64, f64)> = t.rows.iter().filter_map(|r| Some((r.first()?.trim().parse().ok()?, r.get(1)?.trim().parse().ok()?))).collect();
                        for (x, y) in &pts {
                            plots.push((graph::Plot::Point(*x, *y), Color32::from_rgb(200, 90, 70)));
                        }
                        if let Some(f) = graph::fit(&t.model, &pts) {
                            fits.push(f);
                        }
                    }
                    let hover = ui.input(|i| i.pointer.hover_pos());
                    graph::draw_2d(p, &view, &plots, ink, faint, hover);
                    for (i, f) in fits.iter().enumerate() {
                        let pts: Vec<Pos2> = (0..=300)
                            .filter_map(|k| {
                                let x = xmin + (xmax - xmin) * k as f64 / 300.0;
                                let y = graph::fit_eval(f, x);
                                if y.is_finite() && y > ymin - 1e3 && y < ymax + 1e3 { Some(view.to_screen(x, y)) } else { None }
                            })
                            .collect();
                        p.with_clip_rect(r).line(pts, Stroke::new(2.0, Color32::from_rgb(200, 90, 70)));
                        p.text(r.left_bottom() + Vec2::new(8.0, -10.0 - 16.0 * i as f32), egui::Align2::LEFT_BOTTOM, format!("{}   R² = {:.4}", f.expression, f.r2), egui::FontId::proportional(12.0 * z.max(0.8)), Color32::from_rgb(200, 90, 70));
                    }
                }
                for (i, e) in exprs.iter().enumerate() {
                    let pos = r.left_top() + Vec2::new(8.0, 8.0 + i as f32 * 18.0 * z.max(0.8));
                    let unsupported = matches!(graph::classify(&e.text), graph::Plot::Unsupported(_));
                    p.text(pos, egui::Align2::LEFT_TOP, if unsupported { format!("{}  (can't plot)", e.text) } else { e.text.clone() }, egui::FontId::proportional(14.0 * z.max(0.8)), graph::c3(e.color));
                }
            }
            ElementKind::Code { code, lang, w, output } => {
                let r = ERect::from_min_size(w2s(origin, self.scroll, z, el.x, el.y), Vec2::new(w * z, b.h * z));
                p.rect_filled(r, 8.0 * z, if self.dark() { Color32::from_gray(40) } else { Color32::from_rgb(245, 246, 247) });
                p.rect_stroke(r, 8.0 * z, Stroke::new(1.0, Color32::from_gray(210)), egui::StrokeKind::Inside);
                p.text(r.right_top() + Vec2::new(-10.0, 8.0), egui::Align2::RIGHT_TOP, lang, egui::FontId::monospace(11.0 * z), ink.gamma_multiply(0.5));
                let g = p.layout(code.clone(), egui::FontId::monospace(14.0 * z), ink, w * z - 20.0);
                let gh = g.size().y;
                p.galley(r.left_top() + Vec2::new(12.0, 26.0 * z), g, ink);
                if !output.is_empty() {
                    let y = r.top() + 30.0 * z + gh;
                    p.line_segment([Pos2::new(r.left() + 10.0, y), Pos2::new(r.right() - 10.0, y)], Stroke::new(1.0, Color32::from_gray(210)));
                    let g = p.layout(output.clone(), egui::FontId::monospace(13.0 * z), Color32::from_rgb(86, 112, 90), w * z - 20.0);
                    p.galley(Pos2::new(r.left() + 12.0, y + 6.0), g, ink);
                }
            }
            ElementKind::Image { png_b64, w, h, .. } => {
                let r = ERect::from_min_size(w2s(origin, self.scroll, z, el.x, el.y), Vec2::new(w * z, h * z));
                let uri = format!("bytes://img-{}.png", el.id);
                match ui.ctx().try_load_texture(&uri, egui::TextureOptions::LINEAR, egui::SizeHint::default()) {
                    Ok(egui::load::TexturePoll::Ready { texture }) => {
                        p.image(texture.id, r, ERect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    }
                    _ => {
                        use base64::Engine;
                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(png_b64) {
                            ui.ctx().include_bytes(uri, bytes);
                        }
                        p.rect_filled(r, 0.0, Color32::from_gray(240));
                        ui.ctx().request_repaint();
                    }
                }
            }
        }
    }

    fn draw_verdicts(&self, p: &egui::Painter, origin: Pos2, now: f64) {
        // Tutor feedback is three independent marks (the "Tutor feedback" checkboxes):
        // error detection (underline + cross), correctness indicators (tick) and tutor thinking (ring)
        if !self.lib.settings.conversion_enabled {
            return;
        }
        let z = self.zoom;
        let red = Color32::from_rgb(222, 98, 98);
        let tick = self.pal().accent;
        for v in &self.page().verdicts {
            if v.correct == Some(true) && self.lib.settings.correctness_mode && !self.ai_pending.contains_key(&v.group_key) {
                let b = &v.bounds;
                let m = w2s(origin, self.scroll, z, b.right() + 14.0, b.y + 10.0);
                let s = 4.5 * z.max(0.7);
                p.line(vec![m + Vec2::new(-s, 0.0), m + Vec2::new(-s * 0.3, s * 0.75), m + Vec2::new(s, -s * 0.8)], Stroke::new(1.8, tick));
                continue;
            }
            if v.correct == Some(false) && !self.lib.settings.tutor_underline_errors && !self.ai_pending.contains_key(&v.group_key) {
                continue;
            }
            let b = &v.bounds;
            if self.ai_pending.contains_key(&v.group_key) {
                if self.lib.settings.tutor_show_checking {
                    let c = w2s(origin, self.scroll, z, b.right() + 18.0, b.y + 8.0);
                    let a0 = ((now % CHECKING_SPIN_MS) / CHECKING_SPIN_MS) as f32 * std::f32::consts::TAU;
                    let pts: Vec<Pos2> = (0..=16)
                        .map(|i| {
                            let a = a0 + i as f32 / 16.0 * 4.2;
                            c + Vec2::new(a.cos(), a.sin()) * 6.0
                        })
                        .collect();
                    p.line(pts, Stroke::new(1.6, Color32::from_rgb(140, 160, 145)));
                }
                continue;
            }
            if v.correct == Some(false) {
                if self.lib.settings.tutor_underline_errors {
                    let y = b.bottom() + 6.0;
                    let a = w2s(origin, self.scroll, z, b.x - 2.0, y);
                    let c = w2s(origin, self.scroll, z, b.right() + 2.0, y);
                    let pts: Vec<Pos2> = (0..=24)
                        .map(|i| {
                            let t = i as f32 / 24.0;
                            Pos2::new(a.x + (c.x - a.x) * t, a.y + (t * 3.1).sin() * 1.2 * z)
                        })
                        .collect();
                    p.line(pts, Stroke::new(2.0 * z.max(0.7), red.gamma_multiply(0.9)));
                }
                let m = w2s(origin, self.scroll, z, b.right() + 14.0, b.y + 10.0);
                let s = 4.5 * z.max(0.7);
                p.line_segment([m + Vec2::new(-s, -s), m + Vec2::new(s, s)], Stroke::new(1.6, red));
                p.line_segment([m + Vec2::new(-s, s), m + Vec2::new(s, -s)], Stroke::new(1.6, red));
            }
        }
    }

    fn hit_verdict(&self, w: (f32, f32)) -> Option<String> {
        self.page()
            .verdicts
            .iter()
            .find(|v| v.correct == Some(false) && ((w.0 - (v.bounds.right() + 14.0)).powi(2) + (w.1 - (v.bounds.y + 10.0)).powi(2)).sqrt() < 16.0)
            .map(|v| v.group_key.clone())
    }

    fn hit_line(&self, w: (f32, f32)) -> Option<String> {
        self.page().verdicts.iter().find(|v| v.bounds.expand(6.0).contains(w.0, w.1)).map(|v| v.group_key.clone())
    }

    pub fn canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let now = now_ms();
        let (paper, rule, margin) = self.paper_colors();
        let page_mode = self.lib.settings.page_mode;
        let z = self.zoom;
        let left = rect.left() + ((rect.width() - PAGE_WIDTH * z) / 2.0).max(if page_mode { 56.0 * z } else { 0.0 });
        let top = rect.top() + if page_mode { 64.0 * z } else { 0.0 };
        let origin = Pos2::new(left, top);
        let painter = ui.painter_at(rect);
        // the desk around a fixed sheet is the theme's `--canvas-paper`
        let bg = if page_mode { self.pal().desk } else { paper };
        painter.rect_filled(rect, 0.0, bg);
        if resp.hovered() {
            let (scroll, zd, cmd) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command));
            // Scroll behaviour (Settings → Gestures): "zoom" turns the wheel into zoom, "pan" moves the page
            let wheel_zoom = !cmd && self.lib.settings.scroll_behavior == "zoom" && scroll.y != 0.0;
            if zd != 1.0 || wheel_zoom {
                let factor = if zd != 1.0 { zd } else { 1.0 + scroll.y * 0.002 };
                let before = self.zoom;
                self.zoom = (self.zoom * factor).clamp(0.3, 4.0);
                if let Some(hp) = resp.hover_pos() {
                    let wy = (hp.y - origin.y) / before + self.scroll.y;
                    self.scroll.y = wy - (hp.y - origin.y) / self.zoom;
                }
            } else if !cmd {
                self.scroll -= scroll / self.zoom;
            }
        }
        let content_h = self.page().content_bottom().max(PAGE_HEIGHT);
        self.scroll.y = self.scroll.y.clamp(-200.0, content_h + 600.0);
        self.scroll.x = self.scroll.x.clamp(-400.0, 400.0);
        let s2w = |p: Pos2, scroll: Vec2, zoom: f32| -> (f32, f32) { ((p.x - origin.x) / zoom + scroll.x, (p.y - origin.y) / zoom + scroll.y) };
        let paper_type = self.page().paper;
        // fixed paper: whole sheets of the chosen aspect ratio (A4, Letter, 16:9, 4:3, square)
        let sheet_h = PAGE_WIDTH * self.lib.settings.sheet_ratio();
        let sheets = ((content_h + 200.0) / sheet_h).ceil().max(1.0);
        let page_h = if page_mode { sheet_h * sheets } else { PAGE_HEIGHT.max(content_h + 200.0) };
        let paper_rect = if page_mode { ERect::from_min_size(w2s(origin, self.scroll, z, 0.0, 0.0), Vec2::new(PAGE_WIDTH * z, page_h * z)) } else { rect };
        if page_mode {
            painter.rect_filled(paper_rect.translate(Vec2::new(0.0, 2.0)), 12.0, Color32::from_black_alpha(18));
            painter.rect_filled(paper_rect, 12.0, paper);
            painter.rect_stroke(paper_rect, 12.0, Stroke::new(1.0, self.pal().edge), egui::StrokeKind::Inside);
            for k in 1..sheets as usize {
                let sy = w2s(origin, self.scroll, z, 0.0, sheet_h * k as f32).y;
                painter.line_segment([Pos2::new(paper_rect.left(), sy), Pos2::new(paper_rect.right(), sy)], Stroke::new(3.0, self.pal().desk));
            }
        }
        let pp = painter.with_clip_rect(paper_rect.intersect(rect));
        match paper_type {
            Paper::Ruled | Paper::RuledNoMargin => {
                let mut y = ((self.scroll.y / RULED_SPACING).floor() * RULED_SPACING).max(RULED_SPACING * 2.0);
                while w2s(origin, self.scroll, z, 0.0, y).y < rect.bottom() {
                    let sy = w2s(origin, self.scroll, z, 0.0, y).y;
                    pp.line_segment([Pos2::new(paper_rect.left(), sy), Pos2::new(paper_rect.right(), sy)], Stroke::new(1.0, rule));
                    y += RULED_SPACING;
                }
                // "Ruled (margin)" draws the margin line; plain "Ruled" doesn't
                if paper_type == Paper::Ruled {
                    let mx = w2s(origin, self.scroll, z, RULED_MARGIN_X, 0.0).x;
                    pp.line_segment([Pos2::new(mx, rect.top()), Pos2::new(mx, rect.bottom())], Stroke::new(1.0, margin));
                }
            }
            Paper::Grid | Paper::GridUniform | Paper::Dotted => {
                let s = GRID_SPACING;
                // "Grid" has a stronger line every 5 squares; "Grid (uniform)" doesn't
                let major = |v: f32| paper_type == Paper::Grid && ((v / s).round() as i64).rem_euclid(5) == 0;
                let mut y = (self.scroll.y / s).floor() * s;
                while w2s(origin, self.scroll, z, 0.0, y).y < rect.bottom() {
                    let sy = w2s(origin, self.scroll, z, 0.0, y).y;
                    if paper_type != Paper::Dotted {
                        pp.line_segment([Pos2::new(paper_rect.left(), sy), Pos2::new(paper_rect.right(), sy)], Stroke::new(if major(y) { 1.7 } else { 1.0 }, rule));
                    } else {
                        let mut x = 0.0;
                        while x <= PAGE_WIDTH {
                            pp.circle_filled(w2s(origin, self.scroll, z, x, y), DOT_RADIUS * z, rule.gamma_multiply(1.6));
                            x += s;
                        }
                    }
                    y += s;
                }
                if paper_type != Paper::Dotted {
                    let mut x = 0.0;
                    while x <= PAGE_WIDTH {
                        let sx = w2s(origin, self.scroll, z, x, 0.0).x;
                        pp.line_segment([Pos2::new(sx, rect.top()), Pos2::new(sx, rect.bottom())], Stroke::new(if major(x) { 1.7 } else { 1.0 }, rule));
                        x += s;
                    }
                }
            }
            Paper::Blank => {}
        }
        let els = self.page().elements.clone();
        for el in els.iter().filter(|e| matches!(e.kind, ElementKind::Image { .. })) {
            self.draw_element(&painter, origin, el, ui);
        }
        for el in els.iter().filter(|e| !matches!(e.kind, ElementKind::Image { .. })) {
            self.draw_element(&painter, origin, el, ui);
        }
        for id in &self.selection {
            if let Some(el) = els.iter().find(|e| e.id == *id) {
                let b = el.bounds();
                let r = ERect::from_min_max(w2s(origin, self.scroll, z, b.x, b.y), w2s(origin, self.scroll, z, b.right(), b.bottom()));
                painter.rect_stroke(r.expand(4.0), 4.0, Stroke::new(1.0, Color32::from_rgb(86, 112, 90)), egui::StrokeKind::Outside);
            }
        }
        self.draw_verdicts(&painter, origin, now);
        if let Some(d) = &self.drawing {
            let width = if self.tool == Tool::Highlighter { 3.0 } else { self.lib.settings.pen_width };
            let style = if self.tool == Tool::Highlighter { PenStyle::Highlighter } else { self.pen_style };
            if let Some((kind, a, b, c)) = &self.shape_preview {
                let el = Element::new(0.0, 0.0, ElementKind::Shape { kind: *kind, a: *a, b: *b, c: *c, color: self.color, width: self.lib.settings.pen_width.max(2.0) });
                self.draw_element(&painter, origin, &el, ui);
            } else {
                self.draw_stroke(&painter, origin, d, style, self.color, width);
            }
        }
        if self.lasso.len() > 1 {
            painter.add(egui::Shape::dashed_line(&self.lasso, Stroke::new(1.2, Color32::from_rgb(86, 112, 90)), 6.0, 4.0));
        }
        // ---------------- pointer interaction
        let (p1, d1, r1, pos, delta) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.interact_pos(), i.pointer.delta()));
        // Pen buttons (Settings → Pen & stylus): a stylus reports its lower (barrel) button as the
        // secondary button and its upper / eraser channel as the middle one. While held, the
        // chosen tool takes over, then the previous tool comes back ("hold to switch").
        use egui::PointerButton::{Middle, Secondary};
        let (p2, d2, r2, p3, d3, r3) = ui.input(|i| {
            let pt = &i.pointer;
            (pt.button_pressed(Secondary), pt.button_down(Secondary), pt.button_released(Secondary), pt.button_pressed(Middle), pt.button_down(Middle), pt.button_released(Middle))
        });
        if self.button_tool.is_none() && resp.hovered() {
            for (hit, action) in [(p2, self.lib.settings.lower_button.clone()), (p3, self.lib.settings.upper_button.clone())] {
                if let (true, Some(t)) = (hit, pen_button_tool(&action)) {
                    self.button_tool = Some(self.tool);
                    self.tool = t;
                    break;
                }
            }
        }
        let by_button = self.button_tool.is_some();
        let pressed = p1 || (by_button && (p2 || p3));
        let down = d1 || (by_button && (d2 || d3));
        let released = r1 || (by_button && (r2 || r3));
        let force = ui.input(|i| {
            i.events.iter().rev().find_map(|e| match e {
                egui::Event::Touch { force: Some(f), .. } => Some(*f),
                _ => None,
            })
        });
        let over_canvas = pos.map(|p| rect.contains(p)).unwrap_or(false) && resp.hovered();
        if pressed && over_canvas {
            let p = pos.unwrap();
            let w = s2w(p, self.scroll, z);
            if let Some(k) = self.hit_verdict(w) {
                self.popover = Some(Popover { key: k, show_explanation: false });
            } else {
                self.popover = None;
                if let Some((lp, lt)) = self.last_tap {
                    if now - lt < TUTOR_DOUBLE_TAP_GAP_MS && lp.distance(p) < TUTOR_DOUBLE_TAP_RADIUS_PX {
                        if let Some(k) = self.hit_line(w) {
                            self.popover = Some(Popover { key: k, show_explanation: true });
                        }
                    }
                }
                self.last_tap = Some((p, now));
                self.hold_start = Some((p, now));
                match self.tool {
                    Tool::Pen | Tool::Highlighter => {
                        self.pen_down = true;
                        self.drawing = Some(vec![Pt { x: w.0, y: w.1, p: force.unwrap_or(0.5), t: now }]);
                        self.shape_preview = None;
                    }
                    Tool::Eraser => {
                        self.snapshot();
                        self.erase_at(w);
                    }
                    Tool::Lasso => {
                        let hit_sel = self.selection.iter().any(|id| self.page().elements.iter().any(|e| e.id == *id && e.bounds().expand(6.0).contains(w.0, w.1)));
                        if hit_sel {
                            self.snapshot();
                            self.drag_last = Some(p);
                        } else {
                            self.selection.clear();
                            self.lasso = vec![p];
                        }
                    }
                    Tool::Text => {
                        let hit = self.page().elements.iter().rev().find(|e| matches!(e.kind, ElementKind::Text { .. }) && e.bounds().contains(w.0, w.1)).map(|e| e.id);
                        if let Some(id) = hit {
                            self.editing_text = Some(id);
                        } else if self.editing_text.is_none() {
                            self.snapshot();
                            let el = Element::new(w.0, w.1 - 14.0, ElementKind::Text { text: String::new(), size: 24.0, color: self.color, width: (PAGE_WIDTH - w.0 - 40.0).clamp(200.0, 1200.0) });
                            self.editing_text = Some(el.id);
                            self.page_mut().elements.push(el);
                        }
                    }
                    Tool::Hand => {
                        let hit = self
                            .page()
                            .elements
                            .iter()
                            .rev()
                            .find(|e| matches!(e.kind, ElementKind::Graph { .. } | ElementKind::Code { .. }) && e.bounds().contains(w.0, w.1))
                            .map(|e| (e.id, matches!(e.kind, ElementKind::Graph { .. })));
                        self.graph_edit = None;
                        self.code_edit = None;
                        if let Some((id, is_graph)) = hit {
                            if is_graph {
                                self.graph_edit = Some(id);
                            } else {
                                self.code_edit = Some(id);
                            }
                        }
                        self.drag_last = Some(p);
                    }
                }
            }
        }
        if down {
            if let Some(p) = pos {
                let w = s2w(p, self.scroll, z);
                if let Some((hp, ht)) = self.hold_start {
                    if hp.distance(p) > TUTOR_HOLD_CANCEL_PX {
                        self.hold_start = None;
                    } else if now - ht > TUTOR_HOLD_MS && matches!(self.tool, Tool::Lasso | Tool::Hand) {
                        if let Some(k) = self.hit_line(w) {
                            self.popover = Some(Popover { key: k, show_explanation: true });
                        }
                        self.hold_start = None;
                    }
                }
                match self.tool {
                    Tool::Pen | Tool::Highlighter => {
                        let level = self.lib.settings.stroke_stabilization;
                        let is_pen = self.tool == Tool::Pen;
                        if let Some(d) = &mut self.drawing {
                            let raw = Pt { x: w.0, y: w.1, p: force.unwrap_or(0.5), t: now };
                            let last = d.last().cloned();
                            let moved = last.map(|l| (l.x - raw.x).abs() + (l.y - raw.y).abs() > 0.3 / z).unwrap_or(true);
                            if moved && d.len() < MAX_POINTS_PER_STROKE {
                                d.push(ink::stabilize(raw, last, level, z));
                            } else if let Some(l) = last {
                                d.push(Pt { t: now, ..l });
                            }
                            if is_pen && self.shape_preview.is_none() && ink::is_dwelling(d, now) {
                                self.shape_preview = ink::recognize_shape(d);
                            }
                        }
                        self.tutor_dirty_at = None;
                    }
                    Tool::Eraser => self.erase_at(w),
                    Tool::Lasso => {
                        if let Some(last) = self.drag_last {
                            let d = (p - last) / z;
                            let sel = self.selection.clone();
                            for el in self.page_mut().elements.iter_mut().filter(|e| sel.contains(&e.id)) {
                                el.translate(d.x, d.y);
                            }
                            self.drag_last = Some(p);
                        } else if !self.lasso.is_empty() {
                            self.lasso.push(p);
                        }
                    }
                    Tool::Hand => {
                        let mut rotated = false;
                        if let Some(id) = self.graph_edit {
                            if let Some(el) = self.page_mut().elements.iter_mut().find(|e| e.id == id) {
                                if let ElementKind::Graph { three_d: true, yaw, pitch, .. } = &mut el.kind {
                                    *yaw += delta.x * 0.01;
                                    *pitch = (*pitch + delta.y * 0.01).clamp(-1.4, 1.4);
                                    rotated = true;
                                }
                            }
                        }
                        if !rotated && self.drag_last.is_some() {
                            self.scroll -= delta / z;
                        }
                    }
                    Tool::Text => {}
                }
            }
        }
        if released {
            self.hold_start = None;
            match self.tool {
                Tool::Pen | Tool::Highlighter => {
                    if let Some(mut d) = self.drawing.take() {
                        d.dedup_by(|a, b| a.x == b.x && a.y == b.y);
                        self.snapshot();
                        // Scribble to erase (Settings → Gestures): a back-and-forth pen scribble over
                        // ink deletes what it covers instead of adding a stroke.
                        let scribbled = if self.tool == Tool::Pen && self.lib.settings.scribble_erase && self.shape_preview.is_none() {
                            scribble_targets(&d, &self.page().elements, &self.lib.settings.scribble_sensitivity)
                        } else {
                            None
                        };
                        if let Some(ids) = scribbled {
                            self.page_mut().elements.retain(|e| !ids.contains(&e.id));
                            self.pen_down = false;
                            self.pen_up_at = now;
                            self.after_ink_change();
                            d.clear();
                        }
                        if d.is_empty() {
                            // nothing to add (scribble erased ink)
                        } else {
                        let el = if let Some((kind, a, b, c)) = self.shape_preview.take() {
                            Element::new(0.0, 0.0, ElementKind::Shape { kind, a, b, c, color: self.color, width: self.lib.settings.pen_width.max(2.0) })
                        } else {
                            let style = if self.tool == Tool::Highlighter { PenStyle::Highlighter } else { self.pen_style };
                            let width = if self.tool == Tool::Highlighter { 3.0 } else { self.lib.settings.pen_width };
                            Element::new(d[0].x, d[0].y, ElementKind::Stroke { pts: d, style, color: self.color, width })
                        };
                        self.page_mut().elements.push(el);
                        self.pen_down = false;
                        self.pen_up_at = now;
                        self.after_ink_change();
                        }
                    }
                }
                Tool::Lasso => {
                    if self.lasso.len() > 2 {
                        let poly: Vec<(f32, f32)> = self.lasso.iter().map(|p| s2w(*p, self.scroll, z)).collect();
                        self.selection = self
                            .page()
                            .elements
                            .iter()
                            .filter(|e| {
                                let b = e.bounds();
                                point_in_poly((b.x + b.w / 2.0, b.y + b.h / 2.0), &poly)
                            })
                            .map(|e| e.id)
                            .collect();
                    } else if self.drag_last.is_some() {
                        self.after_ink_change();
                    }
                    self.lasso.clear();
                    self.drag_last = None;
                }
                Tool::Eraser => self.after_ink_change(),
                _ => self.drag_last = None,
            }
            // a held pen button was let go: back to the tool from before
            if by_button {
                if let Some(t) = self.button_tool.take() {
                    self.tool = t;
                }
            }
        }
        let typing =self.editing_text.is_some() || ui.ctx().egui_wants_keyboard_input();
        let (del, undo, redo, dup) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z),
                i.modifiers.command && i.key_pressed(egui::Key::D),
            )
        });
        if !typing {
            if del && !self.selection.is_empty() {
                self.snapshot();
                let sel = self.selection.clone();
                self.page_mut().elements.retain(|e| !sel.contains(&e.id));
                self.selection.clear();
                self.after_ink_change();
            }
            if undo {
                self.do_undo();
            }
            if redo {
                self.do_redo();
            }
            if dup && !self.selection.is_empty() {
                self.snapshot();
                let sel = self.selection.clone();
                let dups: Vec<Element> = self
                    .page()
                    .elements
                    .iter()
                    .filter(|e| sel.contains(&e.id))
                    .map(|e| {
                        let mut d = e.clone();
                        d.id = new_id();
                        d.translate(24.0, 24.0);
                        d
                    })
                    .collect();
                self.selection = dups.iter().map(|d| d.id).collect();
                self.page_mut().elements.extend(dups);
                self.after_ink_change();
            }
        }
        self.text_overlay(ui, origin);
        self.tutor_popover(ui, origin);
        if self.drawing.is_some() || !self.ai_pending.is_empty() {
            ui.ctx().request_repaint();
        }
    }

    fn text_overlay(&mut self, ui: &mut egui::Ui, origin: Pos2) {
        let Some(id) = self.editing_text else { return };
        let Some(el) = self.page().elements.iter().find(|e| e.id == id).cloned() else {
            self.editing_text = None;
            return;
        };
        let ElementKind::Text { mut text, size, color, width } = el.kind.clone() else { return };
        let z = self.zoom;
        let pos = w2s(origin, self.scroll, z, el.x, el.y);
        let mut close = false;
        egui::Area::new(egui::Id::new(("textedit", id))).fixed_pos(pos).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            let te = egui::TextEdit::multiline(&mut text)
                .font(egui::FontId::proportional(size * z))
                .text_color(model_c(color))
                .desired_width(width * z)
                .frame(egui::Frame::NONE)
                .hint_text("Type here");
            let r = ui.add(te);
            r.request_focus();
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) || (ui.input(|i| i.pointer.any_pressed()) && !r.contains_pointer()) {
                close = true;
            }
        });
        if let Some(e) = self.page_mut().elements.iter_mut().find(|e| e.id == id) {
            if let ElementKind::Text { text: t, .. } = &mut e.kind {
                if *t != text {
                    *t = text.clone();
                    e.modified = now_ms();
                }
            }
        }
        if close {
            self.editing_text = None;
            if text.trim().is_empty() {
                self.page_mut().elements.retain(|e| e.id != id);
            }
            self.after_ink_change();
        }
    }

    fn erase_at(&mut self, w: (f32, f32)) {
        let r = 10.0 / self.zoom;
        let before = self.page().elements.len();
        self.page_mut().elements.retain(|e| match &e.kind {
            ElementKind::Stroke { pts, .. } => !pts.iter().any(|p| (p.x - w.0).powi(2) + (p.y - w.1).powi(2) < r * r),
            ElementKind::Shape { .. } => !e.bounds().expand(r).contains(w.0, w.1),
            _ => true,
        });
        if self.page().elements.len() != before {
            self.mark_changed();
        }
    }

    fn tutor_popover(&mut self, ui: &mut egui::Ui, origin: Pos2) {
        let Some(pop) = &self.popover else { return };
        let Some(v) = self.page().verdicts.iter().find(|v| v.group_key == pop.key).cloned() else {
            self.popover = None;
            return;
        };
        let show_expl = pop.show_explanation;
        let pos = w2s(origin, self.scroll, self.zoom, v.bounds.right() + 28.0, v.bounds.y);
        let (mut close, mut override_ok, mut expand) = (false, false, false);
        egui::Area::new(egui::Id::new("tutor-pop")).fixed_pos(pos).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(14.0).show(ui, |ui| {
                ui.set_max_width(320.0);
                let (title, col) = match v.correct {
                    Some(false) => ("Take another look", Color32::from_rgb(200, 80, 80)),
                    Some(true) => ("Looks right", Color32::from_rgb(86, 112, 90)),
                    None => ("I'm reading this as", Color32::GRAY),
                };
                ui.label(egui::RichText::new(title).strong().color(col));
                ui.label(egui::RichText::new(if v.text.is_empty() { "(nothing readable)".to_string() } else { v.text.clone() }).monospace());
                if let Some(h) = &v.hint {
                    ui.add_space(4.0);
                    ui.label(h);
                }
                if show_expl {
                    if let Some(e) = &v.explanation {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(e).italics());
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if v.correct == Some(false) {
                        if !show_expl && v.explanation.is_some() && ui.button("Explain").clicked() {
                            expand = true;
                        }
                        if ui.button("I'm right").on_hover_text("Tell the tutor this line is correct").clicked() {
                            override_ok = true;
                        }
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
                ui.label(egui::RichText::new(format!("{} · {} · read {}", v.code, v.domain, v.source)).small().weak());
            });
        });
        if expand {
            if let Some(p) = &mut self.popover {
                p.show_explanation = true;
            }
        }
        if override_ok {
            if let Some(vv) = self.page_mut().verdicts.iter_mut().find(|x| x.group_key == v.group_key) {
                vv.correct = Some(true);
                vv.code = "OK".into();
            }
            close = true;
        }
        if close {
            self.popover = None;
        }
    }
}

pub fn point_in_poly(p: (f32, f32), poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if ((yi > p.1) != (yj > p.1)) && (p.0 < (xj - xi) * (p.1 - yi) / (yj - yi + 1e-9) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}
