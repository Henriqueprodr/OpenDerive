//! Panels and windows: insert menu, pen menu, graph and code editors, search, related pages,
//! practice exams, ask-your-notes chat, study stats, teach-the-reader, settings, import/export,
//! home, and the eframe::App loop (tutor settle timer, autosave, --screenshot).

use crate::ai;
use crate::app::*;
use crate::cas;
use crate::graph;
use crate::ink;
use crate::model::*;
use crate::practice;
use crate::recognize::{Reader, Template};
use crate::search;
use crate::segment;
use eframe::egui::{self, Color32, Pos2, Rect as ERect, Sense, Stroke, Vec2};
use std::collections::HashMap;

impl App {
    pub fn insert_menu(&mut self, ctx: &egui::Context) {
        if !self.show_insert {
            return;
        }
        let mut open = true;
        let mut new_el: Option<Element> = None;
        let mut want_practice = false;
        let mut want_pdf = false;
        let y = (self.page().content_bottom() + 40.0).max(120.0);
        egui::Window::new("Insert").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, Vec2::new(60.0, 60.0)).show(ctx, |ui| {
            if ui.button("Graph (2D)").clicked() {
                new_el = Some(Element::new(150.0, y, ElementKind::Graph { exprs: vec![GraphExpr { text: "y = sin(x)".into(), color: [70, 110, 170], visible: true }], tables: vec![], w: 600.0, h: 380.0, three_d: false, yaw: 0.7, pitch: 0.55, xmin: -6.0, xmax: 6.0, ymin: -4.0, ymax: 4.0 }));
            }
            if ui.button("Graph (3D surface)").clicked() {
                new_el = Some(Element::new(150.0, y, ElementKind::Graph { exprs: vec![GraphExpr { text: "z = sin(x^2 + y^2)".into(), color: [70, 110, 170], visible: true }], tables: vec![], w: 600.0, h: 440.0, three_d: true, yaw: 0.7, pitch: 0.55, xmin: -3.0, xmax: 3.0, ymin: -3.0, ymax: 3.0 }));
            }
            if ui.button("Table with best-fit line").clicked() {
                let rows = vec![vec!["0".into(), "1.1".into()], vec!["1".into(), "2.9".into()], vec!["2".into(), "5.2".into()], vec!["3".into(), "6.8".into()], vec!["4".into(), "9.1".into()]];
                new_el = Some(Element::new(150.0, y, ElementKind::Graph { exprs: vec![], tables: vec![GraphTable { rows, model: "auto".into() }], w: 600.0, h: 380.0, three_d: false, yaw: 0.0, pitch: 0.0, xmin: -1.0, xmax: 6.0, ymin: -1.0, ymax: 12.0 }));
            }
            if ui.button("Code block").clicked() {
                new_el = Some(Element::new(150.0, y, ElementKind::Code { code: "# Python\nfor n in range(1, 6):\n    print(n, n**2)".into(), lang: "python".into(), w: 640.0, output: String::new() }));
            }
            ui.separator();
            if ui.button("Practice exam from my notes").clicked() {
                want_practice = true;
            }
            if ui.button("Import a PDF to write on").clicked() {
                want_pdf = true;
            }
            ui.separator();
            ui.label(egui::RichText::new("Paper").small().weak());
            ui.horizontal(|ui| {
                for (pp, name) in [(Paper::Ruled, "Ruled"), (Paper::Grid, "Grid"), (Paper::Dotted, "Dotted"), (Paper::Blank, "Blank")] {
                    if ui.selectable_label(self.page().paper == pp, name).clicked() {
                        self.page_mut().paper = pp;
                        self.dirty_save = Some(now_ms());
                    }
                }
            });
        });
        if want_practice {
            self.show_practice = true;
            open = false;
        }
        if want_pdf {
            open = false;
            self.import_dialog("pdf");
        }
        if let Some(el) = new_el {
            self.snapshot();
            let id = el.id;
            let is_graph = matches!(el.kind, ElementKind::Graph { .. });
            self.page_mut().elements.push(el);
            if is_graph {
                self.graph_edit = Some(id);
            } else {
                self.code_edit = Some(id);
            }
            self.tool = Tool::Hand;
            self.scroll.y = (y - 120.0).max(0.0);
            self.after_ink_change();
            open = false;
        }
        if !open {
            self.show_insert = false;
        }
    }

    pub fn pen_menu(&mut self, ctx: &egui::Context) {
        if !self.show_pen_menu {
            return;
        }
        let mut open = true;
        let ink_col = self.ink_col();
        egui::Window::new("Pen").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, Vec2::new(-40.0, 60.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for s in [PenStyle::Pen, PenStyle::Pencil, PenStyle::Fountain] {
                    if ui.selectable_label(self.tool == Tool::Pen && self.pen_style == s, s.label()).clicked() {
                        self.tool = Tool::Pen;
                        self.pen_style = s;
                    }
                }
                if ui.selectable_label(self.tool == Tool::Highlighter, "Highlighter").clicked() {
                    self.tool = Tool::Highlighter;
                    self.color = [255, 222, 89, 255];
                }
            });
            ui.add(egui::Slider::new(&mut self.lib.settings.pen_width, WIDTH_MIN..=12.0).text("Width"));
            let colors: Vec<[u8; 4]> = PALETTE.iter().cloned().chain(self.recent_colors.iter().cloned()).collect();
            ui.horizontal(|ui| {
                for c in colors {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    ui.painter().circle_filled(r.center(), 10.0, model_c(c));
                    if self.color == c {
                        ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(1.5, ink_col));
                    }
                    if resp.clicked() {
                        self.color = c;
                    }
                }
            });
            let mut rgb = [self.color[0], self.color[1], self.color[2]];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                self.color = [rgb[0], rgb[1], rgb[2], 255];
                if !PALETTE.contains(&self.color) && !self.recent_colors.contains(&self.color) {
                    self.recent_colors.insert(0, self.color);
                    self.recent_colors.truncate(MAX_RECENT_COLORS);
                }
            }
            ui.label(egui::RichText::new("Hold the pen still at the end of a stroke to snap it to a line, rectangle, triangle or ellipse.").small().weak());
        });
        if !open {
            self.show_pen_menu = false;
        }
    }

    pub fn graph_editor(&mut self, ctx: &egui::Context) {
        let Some(id) = self.graph_edit else { return };
        let Some(idx) = self.page().elements.iter().position(|e| e.id == id) else {
            self.graph_edit = None;
            return;
        };
        let mut open = true;
        let mut changed = false;
        let mut delete = false;
        let cur = self.cur;
        egui::Window::new("Graph").open(&mut open).default_width(330.0).anchor(egui::Align2::RIGHT_TOP, Vec2::new(-16.0, 70.0)).show(ctx, |ui| {
            let el = &mut self.lib.page_mut(cur).unwrap().elements[idx];
            if let ElementKind::Graph { exprs, tables, three_d, xmin, xmax, ymin, ymax, w, h, .. } = &mut el.kind {
                ui.horizontal(|ui| {
                    changed |= ui.selectable_value(three_d, false, "2D").changed();
                    changed |= ui.selectable_value(three_d, true, "3D").changed();
                });
                let mut remove = None;
                for (i, e) in exprs.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        changed |= ui.checkbox(&mut e.visible, "").changed();
                        changed |= ui.color_edit_button_srgb(&mut e.color).changed();
                        changed |= ui.add(egui::TextEdit::singleline(&mut e.text).desired_width(190.0)).changed();
                        if ui.small_button("x").clicked() {
                            remove = Some(i);
                        }
                    });
                    let kind = match graph::classify(&e.text) {
                        graph::Plot::ExplicitY(_) => "function of x",
                        graph::Plot::ExplicitX(_) => "function of y",
                        graph::Plot::Polar(_) => "polar r(θ)",
                        graph::Plot::Parametric(..) => "parametric (t)",
                        graph::Plot::Implicit(_) => "implicit curve",
                        graph::Plot::Inequality(..) => "inequality (shaded)",
                        graph::Plot::Point(..) => "point",
                        graph::Plot::Surface(_) => "surface z(x, y) — shown in 3D",
                        graph::Plot::Unsupported(_) => "can't plot this yet",
                    };
                    ui.label(egui::RichText::new(kind).small().weak());
                }
                if let Some(i) = remove {
                    exprs.remove(i);
                    changed = true;
                }
                if ui.button("+ Expression").clicked() {
                    let cols = [[70, 110, 170], [86, 112, 90], [200, 90, 70], [140, 90, 170]];
                    exprs.push(GraphExpr { text: if *three_d { "z = x*y".into() } else { "y = x^2".into() }, color: cols[exprs.len() % 4], visible: true });
                    changed = true;
                }
                ui.separator();
                ui.label(egui::RichText::new("Window").small().weak());
                ui.horizontal(|ui| {
                    changed |= ui.add(egui::DragValue::new(xmin).prefix("x ").speed(0.1)).changed();
                    changed |= ui.add(egui::DragValue::new(xmax).prefix("to ").speed(0.1)).changed();
                });
                ui.horizontal(|ui| {
                    changed |= ui.add(egui::DragValue::new(ymin).prefix("y ").speed(0.1)).changed();
                    changed |= ui.add(egui::DragValue::new(ymax).prefix("to ").speed(0.1)).changed();
                });
                ui.horizontal(|ui| {
                    changed |= ui.add(egui::DragValue::new(w).prefix("w ").range(200.0..=1000.0)).changed();
                    changed |= ui.add(egui::DragValue::new(h).prefix("h ").range(150.0..=900.0)).changed();
                });
                if *xmax <= *xmin + 1e-6 {
                    *xmax = *xmin + 1.0;
                }
                if *ymax <= *ymin + 1e-6 {
                    *ymax = *ymin + 1.0;
                }
                ui.separator();
                ui.label(egui::RichText::new("Tables and best fit").small().weak());
                for (ti, t) in tables.iter_mut().enumerate() {
                    egui::ComboBox::from_id_salt(("model", id, ti)).selected_text(t.model.clone()).show_ui(ui, |ui| {
                        for m in graph::MODELS_2D {
                            changed |= ui.selectable_value(&mut t.model, m.to_string(), m).changed();
                        }
                    });
                    let mut rm = None;
                    for (ri, r) in t.rows.iter_mut().enumerate() {
                        while r.len() < 2 {
                            r.push(String::new());
                        }
                        ui.horizontal(|ui| {
                            changed |= ui.add(egui::TextEdit::singleline(&mut r[0]).desired_width(60.0)).changed();
                            changed |= ui.add(egui::TextEdit::singleline(&mut r[1]).desired_width(60.0)).changed();
                            if ui.small_button("x").clicked() {
                                rm = Some(ri);
                            }
                        });
                    }
                    if let Some(ri) = rm {
                        t.rows.remove(ri);
                        changed = true;
                    }
                    if ui.small_button("+ Row").clicked() {
                        t.rows.push(vec![String::new(), String::new()]);
                    }
                    let pts: Vec<(f64, f64)> = t.rows.iter().filter_map(|r| Some((r.first()?.trim().parse().ok()?, r.get(1)?.trim().parse().ok()?))).collect();
                    if let Some(f) = graph::fit(&t.model, &pts) {
                        ui.label(egui::RichText::new(format!("{}\nR² = {:.4}  ({})", f.expression, f.r2, f.kind)).monospace());
                    }
                }
                if !*three_d && ui.small_button("+ Table").clicked() {
                    tables.push(GraphTable { rows: vec![vec!["0".into(), "0".into()], vec!["1".into(), "1".into()]], model: "auto".into() });
                    changed = true;
                }
                ui.separator();
                ui.label(egui::RichText::new("With the hand tool, drag a 3D graph to turn it. Hover a gold dot to see where curves cross.").small().weak());
                if ui.button("Delete graph").clicked() {
                    delete = true;
                }
            }
        });
        if delete {
            self.snapshot();
            self.page_mut().elements.retain(|e| e.id != id);
            self.graph_edit = None;
            self.after_ink_change();
        }
        if changed {
            self.mark_changed();
        }
        if !open {
            self.graph_edit = None;
        }
    }

    pub fn code_editor(&mut self, ctx: &egui::Context) {
        let Some(id) = self.code_edit else { return };
        let Some(idx) = self.page().elements.iter().position(|e| e.id == id) else {
            self.code_edit = None;
            return;
        };
        let (mut open, mut run, mut delete, mut explain) = (true, false, false, false);
        let cur = self.cur;
        egui::Window::new("Code").open(&mut open).default_width(460.0).anchor(egui::Align2::RIGHT_TOP, Vec2::new(-16.0, 70.0)).show(ctx, |ui| {
            let el = &mut self.lib.page_mut(cur).unwrap().elements[idx];
            if let ElementKind::Code { code, lang, .. } = &mut el.kind {
                egui::ComboBox::from_id_salt("lang").selected_text(lang.clone()).show_ui(ui, |ui| {
                    for l in ["python", "javascript", "maths", "text"] {
                        ui.selectable_value(lang, l.to_string(), l);
                    }
                });
                ui.add(egui::TextEdit::multiline(code).code_editor().desired_rows(10).desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    run = ui.button("Run").clicked();
                    explain = ui.button("Explain").clicked();
                    delete = ui.button("Delete").clicked();
                });
                ui.label(egui::RichText::new("Python and JavaScript run with the copies installed on this Mac (10 s limit). \"maths\" works out each line.").small().weak());
            }
        });
        if run || explain {
            let (code, lang) = match &self.page().elements[idx].kind {
                ElementKind::Code { code, lang, .. } => (code.clone(), lang.clone()),
                _ => (String::new(), String::new()),
            };
            let out = if run { run_code(&lang, &code) } else { explain_code(&lang, &code) };
            if let ElementKind::Code { output, .. } = &mut self.page_mut().elements[idx].kind {
                *output = out;
            }
            self.mark_changed();
        }
        if delete {
            self.snapshot();
            self.page_mut().elements.retain(|e| e.id != id);
            self.code_edit = None;
            self.after_ink_change();
        }
        if !open {
            self.code_edit = None;
            self.tutor_dirty_at = Some(now_ms());
        }
    }

    pub fn docs(&self) -> Vec<search::Doc> {
        self.lib.all_pages().into_iter().filter_map(|k| self.lib.page(k)).map(|p| search::Doc { page_id: p.id, title: p.title.clone(), text: p.text_content() }).collect()
    }

    pub fn search_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.heading("Search");
        let r = ui.add(egui::TextEdit::singleline(&mut self.search_query).hint_text("Words or ideas").desired_width(f32::INFINITY));
        if r.changed() {
            self.search_hits = search::search(&self.docs(), &self.search_query);
        }
        ui.label(egui::RichText::new("Matches words and meaning (\"slope\" finds derivatives). Handwriting is searchable once read.").small().weak());
        ui.separator();
        let mut open = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for h in &self.search_hits {
                if ui.add(egui::Button::new(egui::RichText::new(&h.title).strong()).frame(false)).clicked() {
                    open = Some(h.page_id);
                }
                ui.label(egui::RichText::new(&h.snippet).small());
                ui.label(egui::RichText::new(format!("match {:.0}% · words {:.0}% · meaning {:.0}%", h.score * 100.0, h.lexical * 100.0, h.semantic * 100.0)).small().weak());
                ui.add_space(6.0);
            }
            if self.search_hits.is_empty() && !self.search_query.is_empty() {
                ui.label("No pages match.");
            }
        });
        if let Some(id) = open {
            if let Some(k) = self.lib.find_page(id) {
                self.open_page(k);
            }
        }
    }

    pub fn related_window(&mut self, ctx: &egui::Context) {
        if !self.show_related {
            return;
        }
        let mut open = true;
        let docs = self.docs();
        let edges = search::related_edges(&docs);
        let idx: HashMap<u64, usize> = docs.iter().enumerate().map(|(i, d)| (d.page_id, i)).collect();
        let e2: Vec<(usize, usize, f32)> = edges.iter().map(|e| (idx[&e.a], idx[&e.b], e.score)).collect();
        let pos = search::layout(docs.len(), &e2, 300);
        let mut go = None;
        let cur_id = self.page().id;
        let ink = self.ink_col();
        egui::Window::new("Related pages").open(&mut open).default_size(Vec2::new(620.0, 520.0)).show(ctx, |ui| {
            ui.label(egui::RichText::new(format!("Pages link themselves when their content is similar (similarity ≥ {}, up to {} links each).", search::EDGE_MIN_SCORE, search::EDGE_NEIGHBORS)).small().weak());
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 440.0), Sense::click());
            let p = ui.painter_at(rect);
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for q in &pos {
                x0 = x0.min(q.0);
                y0 = y0.min(q.1);
                x1 = x1.max(q.0);
                y1 = y1.max(q.1);
            }
            let sc = ((rect.width() - 160.0) / (x1 - x0).max(1.0)).min((rect.height() - 60.0) / (y1 - y0).max(1.0)).min(1.5);
            let map = |q: (f32, f32)| rect.center() + Vec2::new((q.0 - (x0 + x1) / 2.0) * sc, (q.1 - (y0 + y1) / 2.0) * sc);
            for (a, b, s) in &e2 {
                p.line_segment([map(pos[*a]), map(pos[*b])], Stroke::new(0.5 + 3.0 * s, Color32::from_rgba_unmultiplied(86, 112, 90, (60.0 + 190.0 * s.min(1.0)) as u8)));
            }
            for (i, d) in docs.iter().enumerate() {
                let c = map(pos[i]);
                let is_cur = d.page_id == cur_id;
                p.circle_filled(c, if is_cur { 9.0 } else { 7.0 }, if is_cur { Color32::from_rgb(200, 160, 70) } else { Color32::from_rgb(70, 110, 170) });
                p.text(c + Vec2::new(10.0, 0.0), egui::Align2::LEFT_CENTER, &d.title, egui::FontId::proportional(13.0), ink);
                if resp.clicked() {
                    if let Some(h) = resp.interact_pointer_pos() {
                        if h.distance(c) < 12.0 {
                            go = Some(d.page_id);
                        }
                    }
                }
            }
            ui.label(egui::RichText::new("Click a page to open it.").small().weak());
        });
        if let Some(id) = go {
            if let Some(k) = self.lib.find_page(id) {
                self.open_page(k);
            }
        }
        if !open {
            self.show_related = false;
        }
    }

    /// "Related pages link themselves": links for the open page under its title.
    pub fn related_strip(&mut self, ui: &mut egui::Ui) {
        let docs = self.docs();
        let id = self.page().id;
        let mut links: Vec<(u64, String, f32)> = search::related_edges(&docs)
            .into_iter()
            .filter(|e| e.a == id || e.b == id)
            .map(|e| {
                let other = if e.a == id { e.b } else { e.a };
                (other, docs.iter().find(|d| d.page_id == other).map(|d| d.title.clone()).unwrap_or_default(), e.score)
            })
            .collect();
        links.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
        if links.is_empty() {
            return;
        }
        let mut go = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Related:").small().weak());
            for (pid, t, s) in links.iter().take(4) {
                if ui.small_button(t).on_hover_text(format!("similarity {:.0}%", s * 100.0)).clicked() {
                    go = Some(*pid);
                }
            }
        });
        if let Some(pid) = go {
            if let Some(k) = self.lib.find_page(pid) {
                self.open_page(k);
            }
        }
    }

    fn notebook_text(&self) -> String {
        let (s, n, _, _) = self.cur;
        let mut text = String::new();
        for sec in &self.lib.shelves[s].notebooks[n].sections {
            for p in sec.pages.iter().filter(|p| !p.trashed) {
                text.push_str(&p.text_content());
                text.push('\n');
            }
        }
        text
    }

    pub fn practice_window(&mut self, ctx: &egui::Context) {
        if !self.show_practice {
            return;
        }
        if self.practice_topics.is_empty() {
            let text = self.notebook_text();
            let mut t: Vec<(String, bool)> = search::concepts_of(&text)
                .into_iter()
                .filter(|(c, _)| ["calculus", "algebra", "geometry", "trigonometry", "statistics", "physics", "numbers"].contains(c))
                .map(|(c, _)| (c.to_string(), true))
                .collect();
            if t.is_empty() {
                t.push(("algebra".into(), true));
            }
            self.practice_topics = t;
        }
        let (mut open, mut generate, mut insert) = (true, false, false);
        egui::Window::new("Practice exam").open(&mut open).default_width(460.0).show(ctx, |ui| {
            if self.practice_preview.is_empty() {
                ui.label(egui::RichText::new("Topics found in this notebook").strong());
                ui.horizontal_wrapped(|ui| {
                    for (t, on) in self.practice_topics.iter_mut() {
                        ui.checkbox(on, t.as_str());
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut self.practice_custom).hint_text("…or describe what you want (with Claude)"));
                ui.separator();
                ui.label(egui::RichText::new("Questions").strong());
                for (k, label) in practice::QUESTION_TYPES {
                    if let Some(c) = self.practice_counts.iter_mut().find(|c| c.0 == k) {
                        ui.add(egui::Slider::new(&mut c.1, 0..=10).text(label));
                    }
                }
                let mut marks_on = self.practice_total.is_some();
                ui.horizontal(|ui| {
                    ui.checkbox(&mut marks_on, "Total marks");
                    if marks_on {
                        let mut v = self.practice_total.unwrap_or(100);
                        ui.add(egui::DragValue::new(&mut v).range(1..=500));
                        self.practice_total = Some(v);
                    } else {
                        self.practice_total = None;
                    }
                });
                ui.checkbox(&mut self.practice_solutions, "Add a worked-solutions page");
                let total: u32 = self.practice_counts.iter().map(|c| c.1).sum();
                ui.add_space(6.0);
                if self.practice_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        let msgs = ["Gathering your notes…", "Reading your notes…", "Building questions…", "Writing solutions…", "Formatting exam…"];
                        ui.label(msgs[((now_ms() / 2500.0) as usize) % msgs.len()]);
                    });
                } else if ui.add_enabled(total > 0, egui::Button::new(format!("Generate {total} question(s)"))).clicked() {
                    generate = true;
                }
            } else {
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for (i, p) in self.practice_preview.iter().enumerate() {
                        ui.label(egui::RichText::new(format!("{}. {}  [{} mark{}]", i + 1, p.question, p.marks, if p.marks == 1 { "" } else { "s" })).strong());
                        for (oi, o) in p.options.iter().enumerate() {
                            ui.label(format!("   {}  {}", ["A", "B", "C", "D", "E"][oi.min(4)], o));
                        }
                        ui.label(egui::RichText::new(format!("Answer: {}", p.answer)).small().weak());
                        ui.add_space(4.0);
                    }
                });
                ui.horizontal(|ui| {
                    insert = ui.button("Add to notebook").clicked();
                    if ui.button("Start again").clicked() {
                        self.practice_preview.clear();
                    }
                });
            }
        });
        if generate {
            let topics: Vec<String> = self.practice_topics.iter().filter(|t| t.1).map(|t| t.0.clone()).collect();
            let req = practice::Request {
                topics: topics.clone(),
                counts: self.practice_counts.clone(),
                total_marks: self.practice_total,
                include_solutions: self.practice_solutions,
                custom_prompt: self.practice_custom.clone(),
                seed: now_ms() as u64,
            };
            if self.ai_ready() {
                let desc = format!(
                    "question counts by type {:?}; topics {:?}; total marks {:?}; include solutions {}; {}",
                    req.counts.iter().filter(|c| c.1 > 0).collect::<Vec<_>>(),
                    topics,
                    req.total_marks,
                    req.include_solutions,
                    req.custom_prompt
                );
                self.practice_busy = true;
                ai::practice(self.tx.clone(), self.ai_cfg(), self.notebook_text(), desc);
            } else {
                self.practice_preview = practice::generate(&req);
            }
        }
        if insert {
            self.insert_exam();
            open = false;
        }
        if !open {
            self.show_practice = false;
            self.practice_topics.clear();
        }
    }

    fn insert_exam(&mut self) {
        let problems = std::mem::take(&mut self.practice_preview);
        let (s, n, c, _) = self.cur;
        let total: u32 = problems.iter().map(|p| p.marks).sum();
        let ink = [25, 25, 25, 255];
        let mut exam = Page::new("Practice exam");
        exam.auto_title = false;
        exam.elements.push(Element::new(150.0, 60.0, ElementKind::Text { text: "Practice exam".into(), size: 44.0, color: ink, width: 800.0 }));
        exam.elements.push(Element::new(150.0, 122.0, ElementKind::Text { text: format!("{} questions · {} marks · show each step in your working.", problems.len(), total), size: 20.0, color: [110, 110, 110, 255], width: 800.0 }));
        let mut y = 190.0;
        for (i, p) in problems.iter().enumerate() {
            let mut text = format!("{}  {}", i + 1, p.question);
            for (oi, o) in p.options.iter().enumerate() {
                text.push_str(&format!("\n     {}  {}", ["A", "B", "C", "D", "E"][oi.min(4)], o));
            }
            let lines = text.lines().count() as f32;
            exam.elements.push(Element::new(140.0, y, ElementKind::Text { text, size: 24.0, color: ink, width: 760.0 }));
            exam.elements.push(Element::new(930.0, y, ElementKind::Text { text: format!("[{}]", p.marks), size: 20.0, color: [110, 110, 110, 255], width: 80.0 }));
            let box_top = y + lines * 34.0 + 10.0;
            let space = if p.kind == "short-answer" { 250.0 } else { 90.0 };
            exam.elements.push(Element::new(0.0, 0.0, ElementKind::Shape { kind: ShapeKind::Rect, a: (130.0, box_top), b: (1010.0, box_top + space), c: None, color: [200, 205, 210, 255], width: 1.0 }));
            y = box_top + space + 36.0;
        }
        let with_solutions = self.practice_solutions;
        let sec = &mut self.lib.shelves[s].notebooks[n].sections[c];
        sec.pages.push(exam);
        let exam_idx = sec.pages.len() - 1;
        if with_solutions {
            let mut sol = Page::new("Practice exam — worked solutions");
            sol.auto_title = false;
            sol.elements.push(Element::new(150.0, 60.0, ElementKind::Text { text: "Worked solutions".into(), size: 40.0, color: ink, width: 800.0 }));
            let mut y = 140.0;
            for (i, p) in problems.iter().enumerate() {
                let mut text = format!("{}  {}\n", i + 1, p.question);
                for st in &p.solution {
                    text.push_str(&format!("     {st}\n"));
                }
                text.push_str(&format!("     Answer: {}", p.answer));
                let lines = text.lines().count() as f32;
                sol.elements.push(Element::new(140.0, y, ElementKind::Text { text, size: 22.0, color: [60, 85, 65, 255], width: 820.0 }));
                y += lines * 31.0 + 30.0;
            }
            sec.pages.push(sol);
        }
        self.open_page((s, n, c, exam_idx));
        self.dirty_save = Some(now_ms());
        self.toast("Practice exam added. Write your answers in the boxes — the tutor checks your working.");
    }

    pub fn chat_window(&mut self, ctx: &egui::Context) {
        if !self.show_chat {
            return;
        }
        let (mut open, mut send) = (true, false);
        let dark = self.dark();
        egui::Window::new("Ask your notes").open(&mut open).default_size(Vec2::new(440.0, 460.0)).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(340.0).stick_to_bottom(true).show(ui, |ui| {
                for (me, t) in &self.chat_log {
                    let bg = if dark { Color32::from_gray(50) } else if *me { Color32::from_rgb(226, 232, 228) } else { Color32::from_gray(245) };
                    egui::Frame::new().fill(bg).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
                        ui.set_max_width(360.0);
                        ui.label(t);
                    });
                    ui.add_space(4.0);
                }
            });
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.chat_input).hint_text("Ask about anything in your notes").desired_width(320.0));
                if (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || ui.button("Ask").clicked() {
                    send = true;
                }
            });
        });
        if send && !self.chat_input.trim().is_empty() {
            let q = std::mem::take(&mut self.chat_input);
            self.chat_log.push((true, q.clone()));
            let hits = search::search(&self.docs(), &q);
            let passages: Vec<(String, String)> = hits
                .iter()
                .take(5)
                .filter_map(|h| {
                    let p = self.lib.page(self.lib.find_page(h.page_id)?)?;
                    Some((p.title.clone(), p.text_content()))
                })
                .collect();
            if self.ai_ready() {
                ai::chat(self.tx.clone(), self.ai_cfg(), q, passages);
            } else if hits.is_empty() {
                self.chat_log.push((false, "I couldn't find that in your notes.".into()));
            } else {
                let mut a = String::from("From your notes:\n");
                for (i, h) in hits.iter().take(3).enumerate() {
                    a.push_str(&format!("[{}] {} — {}\n", i + 1, h.title, h.snippet));
                }
                a.push_str("\n(Add a Claude key in Settings for written answers.)");
                self.chat_log.push((false, a));
            }
        }
        if !open {
            self.show_chat = false;
        }
    }

    pub fn stats_window(&mut self, ctx: &egui::Context) {
        if !self.show_stats {
            return;
        }
        let mut open = true;
        egui::Window::new("Your study, in numbers").open(&mut open).default_width(420.0).show(ctx, |ui| {
            let pages = self.lib.all_pages();
            let total_ms: f64 = pages.iter().filter_map(|k| self.lib.page(*k)).map(|p| p.study_ms).sum();
            ui.heading(format!("{:.1} hours studied", total_ms / 3_600_000.0));
            ui.label(egui::RichText::new("Counted while you write or read (idle time after 5 s isn't counted).").small().weak());
            ui.separator();
            ui.label(egui::RichText::new("Topics you cover most").strong());
            let mut topics: HashMap<&str, f32> = HashMap::new();
            for k in &pages {
                if let Some(p) = self.lib.page(*k) {
                    for (c, n) in search::concepts_of(&p.text_content()) {
                        *topics.entry(c).or_default() += n;
                    }
                }
            }
            let mut tv: Vec<_> = topics.into_iter().collect();
            tv.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let maxv = tv.first().map(|t| t.1).unwrap_or(1.0);
            for (t, v) in tv.iter().take(6) {
                ui.horizontal(|ui| {
                    ui.add_sized(Vec2::new(100.0, 16.0), egui::Label::new(*t));
                    let (r, _) = ui.allocate_exact_size(Vec2::new(220.0 * v / maxv, 12.0), Sense::hover());
                    ui.painter().rect_filled(r, 3.0, Color32::from_rgb(86, 112, 90));
                });
            }
            ui.separator();
            ui.label(egui::RichText::new("Where you get stuck most").strong());
            let mut by: HashMap<String, u32> = HashMap::new();
            for m in &self.lib.mistakes {
                *by.entry(format!("{} ({})", m.domain, m.code.to_lowercase())).or_default() += 1;
            }
            let mut bv: Vec<_> = by.into_iter().collect();
            bv.sort_by(|a, b| b.1.cmp(&a.1));
            if bv.is_empty() {
                ui.label("No mistakes caught yet.");
            }
            for (k, n) in bv.iter().take(6) {
                ui.label(format!("{n} × {k}"));
            }
            ui.label(egui::RichText::new("Built from your notes, not a form.").small().weak());
        });
        if !open {
            self.show_stats = false;
        }
    }

    /// Shows docs/HOW_IT_WORKS.md (built into the app) with light Markdown formatting.
    pub fn explain_window(&mut self, ctx: &egui::Context) {
        if !self.show_explain {
            return;
        }
        const DOC: &str = include_str!("../../docs/HOW_IT_WORKS.md");
        let mut open = true;
        let ink = self.ink_col();
        egui::Window::new("How OpenDerive works").open(&mut open).default_size(Vec2::new(760.0, 640.0)).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.set_min_width(700.0);
                for line in DOC.lines() {
                    let t = line.trim_end();
                    if t.starts_with("---") && t.chars().all(|c| c == '-') {
                        ui.separator();
                    } else if let Some(h) = t.strip_prefix("# ") {
                        ui.label(egui::RichText::new(h).heading().strong());
                    } else if let Some(h) = t.strip_prefix("## ") {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(h).size(19.0).strong().color(Color32::from_rgb(86, 112, 90)));
                    } else if t.starts_with('|') {
                        if t.contains("---|") {
                            continue;
                        }
                        let cells: Vec<String> = t.trim_matches('|').split('|').map(|c| c.trim().replace("**", "")).collect();
                        ui.label(egui::RichText::new(cells.join("   ·   ")).small().color(ink));
                    } else if t.is_empty() {
                        ui.add_space(4.0);
                    } else {
                        let plain = t.replace("**", "").replace('`', "");
                        ui.label(plain);
                    }
                }
            });
        });
        if !open {
            self.show_explain = false;
        }
    }

    pub fn teach_window(&mut self, ctx: &egui::Context) {
        if !self.show_teach {
            return;
        }
        let (mut open, mut save) = (true, false);
        egui::Window::new("Teach the handwriting reader").open(&mut open).default_width(360.0).show(ctx, |ui| {
            ui.label("Write one symbol in the box, type what it is, and save. The reader learns your handwriting from these examples.");
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(300.0, 220.0), Sense::drag());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 6.0, Color32::WHITE);
            p.rect_stroke(rect, 6.0, Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Inside);
            if resp.drag_started() {
                self.teach_strokes.push(vec![]);
            }
            if resp.dragged() {
                if let (Some(pos), Some(s)) = (resp.interact_pointer_pos(), self.teach_strokes.last_mut()) {
                    s.push((pos.x - rect.left(), pos.y - rect.top()));
                }
            }
            for s in &self.teach_strokes {
                let pts: Vec<Pos2> = s.iter().map(|q| rect.left_top() + Vec2::new(q.0, q.1)).collect();
                p.line(pts, Stroke::new(3.0, Color32::from_gray(20)));
            }
            if self.teach_strokes.iter().any(|s| s.len() > 1) {
                let (guess, score) = self.reader.classify(&self.teach_strokes);
                ui.label(format!("Reads as: {guess}  ({:.0}% sure)", score * 100.0));
            }
            ui.horizontal(|ui| {
                ui.label("It is:");
                ui.add(egui::TextEdit::singleline(&mut self.teach_label).desired_width(60.0));
                if ui.button("Save").clicked() && !self.teach_label.trim().is_empty() && !self.teach_strokes.is_empty() {
                    save = true;
                }
                if ui.button("Clear").clicked() {
                    self.teach_strokes.clear();
                }
            });
            ui.label(egui::RichText::new(format!("{} example(s) taught so far.", self.lib.templates.len())).small().weak());
        });
        if save {
            let t = Template { label: self.teach_label.trim().to_string(), strokes: std::mem::take(&mut self.teach_strokes), user: true };
            self.lib.templates.push(t);
            self.reader = Reader::new(&self.lib.templates);
            self.teach_label.clear();
            self.dirty_save = Some(now_ms());
            self.tutor_dirty_at = Some(0.0);
        }
        if !open {
            self.show_teach = false;
        }
    }

    pub fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let (mut open, mut changed) = (true, false);
        egui::Window::new("Settings").open(&mut open).default_width(380.0).anchor(egui::Align2::RIGHT_TOP, Vec2::new(-16.0, 64.0)).show(ctx, |ui| {
            let s = &mut self.lib.settings;
            ui.label(egui::RichText::new("Tutor").strong());
            changed |= ui.checkbox(&mut s.tutor_enabled, "Check my working as I write").changed();
            changed |= ui.checkbox(&mut s.tutor_underline_errors, "Underline lines with a mistake").changed();
            changed |= ui.checkbox(&mut s.tutor_show_checking, "Show a spinner while checking").changed();
            ui.label(egui::RichText::new("Tap the × next to a line for a hint. Double-tap a line, or hold on it with the lasso or hand tool, to ask about it.").small().weak());
            ui.separator();
            ui.label(egui::RichText::new("Writing").strong());
            changed |= ui.add(egui::Slider::new(&mut s.stroke_stabilization, 0.0..=100.0).text("Stroke smoothing")).changed();
            ui.label(egui::RichText::new(format!("Recommended: {}", ink::RECOMMENDED_STABILIZATION)).small().weak());
            changed |= ui.checkbox(&mut s.page_mode, "Show pages (instead of an endless canvas)").changed();
            changed |= ui.checkbox(&mut s.dark, "Dark mode").changed();
            ui.separator();
            ui.label(egui::RichText::new("Intelligence (optional)").strong());
            ui.label(egui::RichText::new("Everything works offline. Add your own Claude API key to read handwriting and tutor with Claude, write practice exams and answer questions about your notes.").small().weak());
            changed |= ui.checkbox(&mut s.use_ai, "Use Claude").changed();
            ui.horizontal(|ui| {
                ui.label("API key");
                changed |= ui.add(egui::TextEdit::singleline(&mut s.claude_key).password(true).desired_width(220.0)).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Model");
                changed |= ui.add(egui::TextEdit::singleline(&mut s.claude_model).desired_width(220.0)).changed();
            });
        });
        if changed {
            Self::style(ctx, &self.lib.settings.theme);
            self.dirty_save = Some(now_ms());
            self.tutor_dirty_at = Some(0.0);
        }
        if !open {
            self.show_settings = false;
        }
    }

    pub fn more_menu(&mut self, ctx: &egui::Context) {
        if !self.show_more {
            return;
        }
        let mut open = true;
        let mut action: Option<&'static str> = None;
        egui::Window::new("More").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::RIGHT_TOP, Vec2::new(-16.0, 64.0)).show(ctx, |ui| {
            ui.set_min_width(240.0);
            for (label, a) in [("Ask your notes…", "chat"), ("Related pages map", "related"), ("Your study, in numbers", "stats"), ("Practice exam from my notes…", "practice"), ("Teach the handwriting reader…", "teach"), ("How OpenDerive works", "explain")] {
                if ui.button(label).clicked() {
                    action = Some(a);
                }
            }
            ui.separator();
            ui.label(egui::RichText::new("Export this page").small().weak());
            ui.horizontal(|ui| {
                for (f, a) in [("LaTeX", "x-tex"), ("PDF", "x-pdf"), ("PNG", "x-png"), ("SVG", "x-svg")] {
                    if ui.button(f).clicked() {
                        action = Some(a);
                    }
                }
            });
            if ui.button("Export whole notebook (PDF)").clicked() {
                action = Some("nb-pdf");
            }
            if ui.button("Export whole notebook (LaTeX)").clicked() {
                action = Some("nb-tex");
            }
            ui.separator();
            ui.label(egui::RichText::new("Import").small().weak());
            ui.horizontal(|ui| {
                for (f, a) in [("PDF", "i-pdf"), ("OneNote", "i-one"), ("Goodnotes", "i-gn")] {
                    if ui.button(f).clicked() {
                        action = Some(a);
                    }
                }
            });
            ui.separator();
            if ui.button("Re-check this page").clicked() {
                action = Some("recheck");
            }
        });
        if let Some(a) = action {
            open = false;
            match a {
                "chat" => self.show_chat = true,
                "related" => self.show_related = true,
                "stats" => self.show_stats = true,
                "practice" => self.show_practice = true,
                "teach" => self.show_teach = true,
                "explain" => self.show_explain = true,
                "x-tex" => self.export("LaTeX", false),
                "x-pdf" => self.export("PDF", false),
                "x-png" => self.export("PNG", false),
                "x-svg" => self.export("SVG", false),
                "nb-pdf" => self.export("PDF", true),
                "nb-tex" => self.export("LaTeX", true),
                "i-pdf" => self.import_dialog("pdf"),
                "i-one" => self.import_dialog("one"),
                "i-gn" => self.import_dialog("goodnotes"),
                _ => {
                    self.rechecks.clear();
                    let id = self.page().id;
                    self.ai_texts.remove(&id);
                    self.tutor_dirty_at = Some(0.0);
                }
            }
        }
        if !open {
            self.show_more = false;
        }
    }

    fn export(&mut self, fmt: &str, whole: bool) {
        let title = self.page().title.clone();
        let (ext, name) = match fmt {
            "LaTeX" => ("tex", "LaTeX"),
            "PDF" => ("pdf", "PDF"),
            "PNG" => ("png", "PNG image"),
            _ => ("svg", "SVG image"),
        };
        let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}.{ext}", sanitize(&title))).add_filter(name, &[ext]).save_file() else { return };
        if fmt == "PNG" {
            self.scroll = Vec2::ZERO;
            self.export_png_request = Some(path);
            return;
        }
        let pages: Vec<&Page> = if whole {
            let (s, n, _, _) = self.cur;
            self.lib.shelves[s].notebooks[n].sections.iter().flat_map(|c| c.pages.iter()).filter(|p| !p.trashed).collect()
        } else {
            vec![self.page()]
        };
        let res = match fmt {
            "LaTeX" => crate::export::write_staged(&path, crate::export::to_latex(&pages).as_bytes()),
            "PDF" => crate::export::write_staged(&path, &crate::export::to_pdf(&pages)),
            _ => crate::export::write_staged(&path, crate::export::to_svg(pages[0]).as_bytes()),
        };
        match res {
            Ok(_) => self.toast(format!("Exported {}", path.display())),
            Err(e) => self.toast(format!("Export failed: {e}")),
        }
    }

    pub fn import_dialog(&mut self, kind: &str) {
        let (name, exts): (&str, &[&str]) = match kind {
            "pdf" => ("PDF", &["pdf"]),
            "one" => ("OneNote section", &["one"]),
            _ => ("Goodnotes document", &["goodnotes"]),
        };
        let Some(path) = rfd::FileDialog::new().add_filter(name, exts).pick_file() else { return };
        self.import_path(kind, &path);
    }

    /// Files given on the command line when OpenDerive starts: skip the program name, send every
    /// path through the import gate, and open the first argument whose lowercased name ends in
    /// ".pdf".
    pub fn open_launch_args(&mut self, args: &[String]) {
        let paths = launch_import_paths(args);
        for (kind, p) in paths {
            self.import_path(kind, &p);
        }
    }

    /// Files dragged onto the window. PDFs go through the open-file hand-off; other readable
    /// files through the import gate. While files hover, a drop hint covers the window.
    pub fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.open_file.take_pending() {
            self.import_path("pdf", &p);
        }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for p in dropped {
            match import_kind(&p) {
                Some("pdf") => {
                    if let Some(p) = self.open_file.deliver(p) {
                        self.import_path("pdf", &p);
                    }
                }
                Some(kind) => self.import_path(kind, &p),
                None => self.toast("OpenDerive can open PDF, OneNote and Goodnotes files."),
            }
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let pal = self.pal();
            let r = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop_hint")));
            painter.rect_filled(r, 0.0, pal.bg.gamma_multiply(0.85));
            painter.rect_stroke(r.shrink(16.0), 12.0, egui::Stroke::new(2.0, pal.accent), egui::StrokeKind::Inside);
            painter.text(r.center(), egui::Align2::CENTER_CENTER, "Drop to import into this notebook", egui::FontId::proportional(crate::shell::TEXT_XL), pal.text);
        }
    }

    pub fn import_path(&mut self, kind: &str, path: &std::path::Path) {
        let allowed: &[&str] = if kind == "pdf" { &["pdf"] } else { &crate::import::IMPORT_EXTENSIONS };
        let bytes = match crate::import::read_gated_bytes(path, allowed, crate::import::import_cap_bytes(path)) {
            Ok(b) => b,
            Err(e) => {
                self.toast(e);
                return;
            }
        };
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported").to_string();
        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("import").to_string();
        let res = match kind {
            "pdf" => crate::import::pdf_pages(bytes, &stem).map(|pages| crate::import::Imported { section_title: stem.clone(), pages, note: String::new() }),
            "one" => crate::import::onenote_section(&bytes, &fname),
            _ => crate::import::goodnotes(&bytes, &stem),
        };
        match res {
            Ok(imp) => {
                let (s, n, _, _) = self.cur;
                let count = imp.pages.len();
                self.lib.shelves[s].notebooks[n].sections.push(Section { id: new_id(), title: imp.section_title, pages: imp.pages });
                let c = self.lib.shelves[s].notebooks[n].sections.len() - 1;
                self.open_page((s, n, c, 0));
                self.dirty_save = Some(now_ms());
                self.toast(format!("Imported {count} page(s). {}", imp.note));
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn home(&mut self, ui: &mut egui::Ui) {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| ui.heading("Your notebooks"));
        ui.add_space(16.0);
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(40.0);
            for (si, shelf) in self.lib.shelves.iter().enumerate() {
                for (ni, nb) in shelf.notebooks.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(150.0, 200.0), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(r.translate(Vec2::new(0.0, 3.0)), 10.0, Color32::from_black_alpha(20));
                    p.rect_filled(r, 10.0, graph::c3(nb.color));
                    p.rect_filled(ERect::from_min_size(r.left_top(), Vec2::new(14.0, r.height())), egui::CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }, Color32::from_black_alpha(40));
                    p.text(r.left_top() + Vec2::new(24.0, 20.0), egui::Align2::LEFT_TOP, &nb.title, egui::FontId::proportional(18.0), Color32::WHITE);
                    let pages: usize = nb.sections.iter().map(|s| s.pages.iter().filter(|p| !p.trashed).count()).sum();
                    p.text(r.left_bottom() + Vec2::new(24.0, -16.0), egui::Align2::LEFT_BOTTOM, format!("{pages} pages"), egui::FontId::proportional(13.0), Color32::from_white_alpha(220));
                    if resp.clicked() {
                        open = Some((si, ni, 0, 0));
                    }
                    ui.add_space(18.0);
                }
            }
        });
        ui.add_space(24.0);
        ui.horizontal(|ui| {
            ui.add_space(40.0);
            ui.label(egui::RichText::new("Recent pages").strong());
        });
        let mut recent: Vec<(f64, PageKey, String)> = self.lib.all_pages().into_iter().filter_map(|k| self.lib.page(k).map(|p| (p.modified, k, p.title.clone()))).collect();
        recent.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        for (_, k, t) in recent.into_iter().take(8) {
            ui.horizontal(|ui| {
                ui.add_space(40.0);
                if ui.link(t).clicked() {
                    open = Some(k);
                }
            });
        }
        if let Some(k) = open {
            self.open_page(k);
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frames += 1;
        if *self.shot_done.lock().unwrap() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        ctx.request_repaint();
        if self.frames == 120 {
            let done = self.shot_done.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                save_color_image(&img, &path, None);
                *done.lock().unwrap() = true;
            })));
        }
    }

    fn handle_png_export(&mut self, ctx: &egui::Context, canvas: ERect) {
        if let Some(path) = self.export_png_request.take() {
            let ppp = ctx.pixels_per_point();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                let crop = ((canvas.left() * ppp) as usize, (canvas.top() * ppp) as usize, (canvas.width() * ppp) as usize, (canvas.height() * ppp) as usize);
                save_color_image(&img, &path, Some(crop));
            })));
            self.toast("Exported PNG");
        }
    }
}

pub fn save_color_image(img: &egui::ColorImage, path: &std::path::Path, crop: Option<(usize, usize, usize, usize)>) {
    let [w, h] = img.size;
    let (x0, y0, cw, ch) = crop.unwrap_or((0, 0, w, h));
    let (cw, ch) = (cw.min(w.saturating_sub(x0)), ch.min(h.saturating_sub(y0)));
    let mut buf = image::RgbaImage::new(cw as u32, ch as u32);
    for y in 0..ch {
        for x in 0..cw {
            let c = img.pixels[(y + y0) * w + x + x0];
            buf.put_pixel(x as u32, y as u32, image::Rgba([c.r(), c.g(), c.b(), 255]));
        }
    }
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = buf.save(path);
}

/// Which launch arguments become imports, and with which reader: arguments after the program
/// name each go through the extension gate, and the first ".pdf" (case-insensitive suffix
/// test) is the one opened as a document.
pub fn launch_import_paths(args: &[String]) -> Vec<(&'static str, std::path::PathBuf)> {
    let mut out = vec![];
    if args.len() < 2 {
        return out;
    }
    let mut pdf_done = false;
    let mut skip_next = false;
    for a in &args[1..] {
        if skip_next {
            skip_next = false;
            continue;
        }
        if a.starts_with("--") {
            skip_next = matches!(a.as_str(), "--screenshot" | "--export-icon");
            continue;
        }
        let p = std::path::PathBuf::from(a);
        if !p.is_file() {
            continue;
        }
        let Some(kind) = import_kind(&p) else { continue };
        if kind == "pdf" {
            // only the first PDF is opened
            if pdf_done {
                continue;
            }
            pdf_done = true;
        }
        out.push((kind, p));
    }
    out
}

/// Which reader handles a file, after the same 10-extension gate as `read_gated_bytes`.
/// The suffix test is on the lowercased name. None when the gate refuses it or OpenDerive has
/// no reader.
pub fn import_kind(p: &std::path::Path) -> Option<&'static str> {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if !crate::import::IMPORT_EXTENSIONS.contains(&ext.as_str()) {
        return None;
    }
    match ext.as_str() {
        "pdf" => Some("pdf"),
        "one" | "onepkg" => Some("one"),
        "goodnotes" => Some("goodnotes"),
        _ => None, // accepted by the gate but no reader in OpenDerive (docx, freenotes, …)
    }
}

/// The open-file hand-off: before the window is ready a newer PDF replaces the pending one;
/// once it is ready (the first take sets the flag) every PDF is delivered at once.
#[derive(Default)]
pub struct OpenFileState {
    pub ready: bool,
    pub pending: Option<std::path::PathBuf>,
}

impl OpenFileState {
    /// Returns the path to open now, or None when it was parked as pending.
    pub fn deliver(&mut self, p: std::path::PathBuf) -> Option<std::path::PathBuf> {
        if self.ready {
            Some(p)
        } else {
            self.pending = Some(p);
            None
        }
    }
    pub fn take_pending(&mut self) -> Option<std::path::PathBuf> {
        self.ready = true;
        self.pending.take()
    }
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect()
}

/// Run a code block with the interpreter installed on this computer (10 s limit).
pub fn run_code(lang: &str, code: &str) -> String {
    if lang == "maths" {
        return code
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| match cas::parse(l) {
                Ok(e) => format!("{l} = {}", cas::fmt_num(cas::eval(&e, &Default::default()))),
                Err(e) => format!("{l}: {e}"),
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    let (prog, arg) = match lang {
        "python" => ("python3", "-c"),
        "javascript" => ("node", "-e"),
        _ => return "Pick python, javascript or maths to run this block.".into(),
    };
    let child = std::process::Command::new(prog).arg(arg).arg(code).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn();
    let Ok(mut child) = child else { return format!("{prog} isn't installed on this Mac.") };
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed().as_secs() >= 10 => {
                let _ = child.kill();
                return "Stopped after 10 seconds.".into();
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => return e.to_string(),
        }
    }
    match child.wait_with_output() {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).to_string();
            s.push_str(&String::from_utf8_lossy(&o.stderr));
            s.lines().take(40).collect::<Vec<_>>().join("\n")
        }
        Err(e) => e.to_string(),
    }
}

/// Offline "explain": a short structural walkthrough (Claude would write prose; offline is line-by-line).
pub fn explain_code(lang: &str, code: &str) -> String {
    let mut out = vec![];
    for (i, l) in code.lines().enumerate() {
        let t = l.trim();
        let what = if t.is_empty() {
            continue;
        } else if t.starts_with('#') || t.starts_with("//") {
            "comment"
        } else if t.starts_with("for ") || t.starts_with("while ") {
            "loop: repeats the indented lines"
        } else if t.starts_with("if ") || t.starts_with("elif ") || t.starts_with("else") {
            "decision: runs the next lines only when the condition holds"
        } else if t.starts_with("def ") || t.starts_with("function ") {
            "defines a function"
        } else if t.starts_with("return") {
            "sends a value back to the caller"
        } else if t.contains("print(") || t.contains("console.log(") {
            "shows a value"
        } else if t.contains('=') && !t.contains("==") {
            "stores a value in a variable"
        } else {
            "runs an expression"
        };
        out.push(format!("line {}: {what}", i + 1));
    }
    format!("{lang}: {} line(s)\n{}", code.lines().count(), out.join("\n"))
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        crate::titlebar::center_buttons(frame, crate::titlebar::CENTER_Y, crate::titlebar::INSET_X);
        self.guard_close(&ctx);
        self.handle_dropped_files(&ctx);
        self.poll_ai();
        let now = now_ms();
        // study time: count while in use (idle time after 5 s isn't counted)
        let active = ctx.input(|i| i.pointer.is_moving() || i.pointer.any_down() || !i.events.is_empty());
        if active {
            if now - self.last_tick < 5000.0 && self.screenshot.is_none() {
                let dt = now - self.last_tick;
                self.page_mut().study_ms += dt;
            }
            self.last_tick = now;
        }
        // tutor settle: 1200 ms after pen-up (settleDelayFromPenUp)
        if let Some(t) = self.tutor_dirty_at {
            let due = if t == 0.0 { 0.0 } else { self.pen_up_at.max(t) + segment::SETTLE_DELAY_MS };
            if !self.pen_down && now >= due {
                self.tutor_dirty_at = None;
                self.run_tutor();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(segment::SETTLE_RETRY_MS as u64));
            }
        }
        if let Some(t) = self.dirty_save {
            if self.screenshot.is_some() {
                self.dirty_save = None;
            } else if now - t > 1500.0 {
                self.lib.save();
                self.dirty_save = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        use crate::shell::View;
        if self.show_home {
            self.show_home = false;
            self.view = View::Home;
        }
        if self.show_settings {
            self.show_settings = false;
            self.settings_open = true;
        }
        let pal = self.pal();
        let mut canvas_rect = ERect::NOTHING;
        if self.view != View::Editor {
            egui::Panel::left("nav").exact_size(232.0).resizable(false).frame(egui::Frame::new().fill(pal.side)).show(ui, |ui| self.nav_sidebar(ui));
            egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.bg)).show(ui, |ui| match self.view {
                View::Home => self.home_view(ui),
                View::Library => self.library_view(ui),
                View::Recent => self.recent_view(ui),
                View::Graph => self.graph_view(ui),
                View::Trash => self.trash_view(ui),
                View::Editor => {}
            });
        } else {
            if self.lib.page(self.cur).is_none() {
                self.cur = self.lib.all_pages().first().cloned().unwrap_or((0, 0, 0, 0));
            }
            egui::Panel::top("toolbar").exact_size(60.0).frame(egui::Frame::new().fill(pal.bg)).show(ui, |ui| self.editor_topbar(ui));
            if self.show_sidebar {
                let frame = egui::Frame::new().fill(pal.side);
                if self.lib.settings.handedness == "Left" {
                    egui::Panel::right("notebook").exact_size(300.0).resizable(false).frame(frame).show(ui, |ui| self.notebook_pane(ui));
                } else {
                    egui::Panel::left("notebook").exact_size(300.0).resizable(false).frame(frame).show(ui, |ui| self.notebook_pane(ui));
                }
            }
            if self.show_search {
                egui::Panel::right("search").default_size(300.0).frame(egui::Frame::new().fill(pal.side).inner_margin(12.0)).show(ui, |ui| self.search_panel(ui));
            }
            egui::CentralPanel::default().frame(egui::Frame::new().fill(ui.visuals().panel_fill)).show(ui, |ui| {
                canvas_rect = ui.available_rect_before_wrap();
                self.canvas(ui);
            });
            if self.view == View::Editor {
                self.tool_palette(&ctx, canvas_rect);
            }
        }
        self.insert_menu(&ctx);
        self.pen_menu(&ctx);
        self.more_menu(&ctx);
        self.graph_editor(&ctx);
        self.code_editor(&ctx);
        self.settings_modal(&ctx);
        self.rename_windows(&ctx);
        self.related_window(&ctx);
        self.practice_window(&ctx);
        self.chat_window(&ctx);
        self.stats_window(&ctx);
        self.teach_window(&ctx);
        self.explain_window(&ctx);
        if let Some((msg, t)) = self.status.clone() {
            if now - t < 4500.0 {
                egui::Area::new(egui::Id::new("toast")).anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0)).show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).inner_margin(10.0).show(ui, |ui| {
                        ui.label(msg);
                    });
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            } else {
                self.status = None;
            }
        }
        self.handle_png_export(&ctx, canvas_rect);
        self.handle_screenshot(&ctx);
    }

    fn on_exit(&mut self) {
        if self.screenshot.is_none() {
            self.lib.save();
        }
    }
}
