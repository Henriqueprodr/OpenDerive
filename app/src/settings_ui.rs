//! The Settings pages. Rows that only matter on touch screens (palm rejection, Apple Pencil,
//! draw with finger, pinch to zoom) are hidden, because a Mac has no touch screen.

use crate::app::App;
use crate::model::*;
use crate::shell::*;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

pub const THEMES: [(&str, &str); 4] = [("light", "Light"), ("dark", "Dark"), ("sepia", "Sepia"), ("high-contrast", "High contrast")];
pub const ASPECTS: [(&str, &str); 5] = [("a4", "A4"), ("letter", "Letter"), ("16:9", "16:9"), ("4:3", "4:3"), ("square", "Square")];
pub const BUTTON_ACTIONS: [(&str, &str); 5] = [("eraser", "Eraser"), ("cursor", "Cursor"), ("lasso", "Lasso"), ("pan", "Pan"), ("none", "None")];
pub const RECOMMENDED_STABILIZATION: f32 = 35.0;

/// Link schemes OpenDerive will hand to the system; everything else is refused.
pub const EXTERNAL_SCHEMES: [&str; 4] = ["http://", "https://", "mailto:", "tel:"];

pub fn allowed_external(url: &str) -> bool {
    !url.is_empty() && EXTERNAL_SCHEMES.iter().any(|s| url.starts_with(s))
}

/// Open a web page or mail/phone link in the system's default app (allowed schemes only).
pub fn open_external(url: &str) -> Result<(), String> {
    if !allowed_external(url) {
        return Err(format!("OpenDerive only opens web, mail and phone links ({url})."));
    }
    std::process::Command::new("open").arg(url).spawn().map(|_| ()).map_err(|e| format!("Couldn't open {url}: {e}"))
}

/// Plain name of the AI that reads handwriting for a provider setting.
pub fn provider_name(p: &str) -> &'static str {
    match p {
        "claude_code" => "Claude (your Claude plan)",
        "chatgpt" => "ChatGPT (your ChatGPT plan)",
        "api_key" => "Claude (API key)",
        _ => "The built-in reader on this Mac",
    }
}

pub fn section_description(title: &str) -> &'static str {
    match title {
        "General" => "Which hand you write with, so OpenDerive keeps its controls out of your way.",
        "Theme" => "Paper colour and ink palette across the whole app.",
        "Paper & layout" => "What a brand-new page looks like: infinite canvas or a bounded sheet, its proportions, and the ruling behind your ink.",
        "Pen & stylus" => "How your stylus is interpreted: smoothing out hand jitter, how hard we try to ignore your palm, and what the barrel buttons do.",
        "Gestures & touch" => "What your fingers do on the page: draw or move it, erase, zoom and scroll.",
        "Tutor & recognition" => "Live math feedback and handwriting recognition: shown on the ink itself, never in a chat window. OpenDerive never edits your work.",
        "Keyboard shortcuts" => "The keys that save you a trip to the toolbar.",
        "Account" => "Your Claude subscription through your Claude Code login, and a local backup you can take anywhere.",
        "Connections" => "The AI that powers OpenDerive: reading your handwriting, checking your working, titles, answers about your notes and practice questions. Sign in with the plan you already have.",
        _ => "Version and updates.",
    }
}

fn group_label(ui: &mut egui::Ui, text: &str, pal: &Pal) {
    ui.add_space(30.0);
    ui.label(egui::RichText::new(text).font(semibold(14.0)).color(pal.muted));
    ui.add_space(2.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.right(), r.top())], Stroke::new(1.0, pal.line));
}

fn dropdown(ui: &mut egui::Ui, id: &str, value: &mut String, options: &[(&str, &str)]) -> bool {
    let before = value.clone();
    let shown = options.iter().find(|o| o.0 == value.as_str()).map(|o| o.1).unwrap_or("");
    egui::ComboBox::from_id_salt(id).width(170.0).selected_text(shown).show_ui(ui, |ui| {
        for (v, l) in options {
            ui.selectable_value(value, v.to_string(), *l);
        }
    });
    *value != before
}

/// segmented control over (value, label) pairs
fn seg_values(ui: &mut egui::Ui, options: &[(&str, &str)], value: &mut String, pal: &Pal) -> bool {
    let labels: Vec<&str> = options.iter().map(|o| o.1).collect();
    let mut shown = options.iter().find(|o| o.0 == value.as_str()).map(|o| o.1.to_string()).unwrap_or_default();
    if segmented(ui, &labels, &mut shown, pal) {
        if let Some(o) = options.iter().find(|o| o.1 == shown) {
            *value = o.0.to_string();
            return true;
        }
    }
    false
}

/// A theme swatch (desk, sheet with three rules, a line of ink and an accent tick).
fn theme_tile(ui: &mut egui::Ui, theme: &str, label: &str, active: bool, pal: &Pal) -> bool {
    let t = pal_for(theme);
    let (rect, resp) = ui.allocate_exact_size(vec2(132.0, 118.0), Sense::click());
    let p = ui.painter();
    let sw = Rect::from_min_size(rect.min, vec2(132.0, 88.0));
    p.rect_filled(sw, 8.0, t.desk);
    let sheet = Rect::from_min_max(pos2(sw.left() + 6.0, sw.top() + 8.0), pos2(sw.right() - 6.0, sw.bottom()));
    p.rect_filled(sheet, egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, t.page);
    p.rect_stroke(sheet, egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, Stroke::new(1.0, t.edge), StrokeKind::Inside);
    for k in 0..3 {
        let y = sheet.top() + 19.0 + k as f32 * 16.5;
        p.line_segment([pos2(sheet.left() + 5.0, y), pos2(sheet.right() - 5.0, y)], Stroke::new(0.8, t.rule));
    }
    // a handwritten "f(x)=x²" stand-in: a few loops of ink, then the accent tick
    let base = pos2(sheet.left() + 10.0, sheet.top() + 52.0);
    let ink: Vec<Pos2> = (0..=60)
        .map(|i| {
            let u = i as f32 / 60.0;
            pos2(base.x + u * 78.0, base.y - 8.0 - (u * 26.0).sin() * 6.0 * (1.0 - (u * 2.0 - 1.0).abs() * 0.4))
        })
        .collect();
    p.line(ink, Stroke::new(1.6, t.ink));
    let tk = pos2(sheet.right() - 22.0, sheet.top() + 48.0);
    p.line(vec![tk, tk + vec2(4.0, 4.5), tk + vec2(12.0, -6.5)], Stroke::new(2.0, t.accent));
    if active {
        p.rect_stroke(sw.expand(2.0), 10.0, Stroke::new(2.0, pal.accent), StrokeKind::Outside);
    } else if resp.hovered() {
        p.rect_stroke(sw.expand(1.0), 9.0, Stroke::new(1.0, pal.input_line), StrokeKind::Outside);
    }
    p.text(pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, label, if active { semibold(14.0) } else { medium(14.0) }, if active { pal.text } else { pal.muted });
    resp.clicked()
}

/// A ruling preview tile for Settings → Paper & layout → Background.
fn paper_tile(ui: &mut egui::Ui, kind: Paper, active: bool, pal: &Pal) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(104.0, 104.0), Sense::click());
    let p = ui.painter();
    let sw = Rect::from_min_size(rect.min, vec2(104.0, 74.0));
    p.rect_filled(sw, 7.0, pal.page);
    p.rect_stroke(sw, 7.0, Stroke::new(1.0, if active { pal.accent } else { pal.card_line }), StrokeKind::Inside);
    let clip = p.with_clip_rect(sw.shrink(2.0));
    let rule = pal.rule;
    match kind {
        Paper::Ruled | Paper::RuledNoMargin => {
            for k in 1..6 {
                let y = sw.top() + k as f32 * 12.0;
                clip.line_segment([pos2(sw.left(), y), pos2(sw.right(), y)], Stroke::new(1.0, rule));
            }
            if kind == Paper::Ruled {
                clip.line_segment([pos2(sw.left() + 16.0, sw.top()), pos2(sw.left() + 16.0, sw.bottom())], Stroke::new(1.0, pal.margin));
            }
        }
        Paper::Grid | Paper::GridUniform => {
            for k in 0..14 {
                let w = if kind == Paper::Grid && k % 5 == 0 { 1.6 } else { 0.8 };
                let x = sw.left() + k as f32 * 8.0;
                let y = sw.top() + k as f32 * 8.0;
                clip.line_segment([pos2(x, sw.top()), pos2(x, sw.bottom())], Stroke::new(w, rule));
                clip.line_segment([pos2(sw.left(), y), pos2(sw.right(), y)], Stroke::new(w, rule));
            }
        }
        Paper::Dotted => {
            for i in 1..13 {
                for j in 1..9 {
                    clip.circle_filled(pos2(sw.left() + i as f32 * 8.0, sw.top() + j as f32 * 8.0), 1.1, rule.gamma_multiply(1.6));
                }
            }
        }
        Paper::Blank => {}
    }
    if active {
        p.rect_stroke(sw.expand(2.0), 9.0, Stroke::new(2.0, pal.accent), StrokeKind::Outside);
    }
    p.text(pos2(rect.center().x, rect.bottom() - 11.0), Align2::CENTER_CENTER, kind.label(), if active { semibold(13.5) } else { medium(13.5) }, if active { pal.text } else { pal.muted });
    resp.clicked()
}

/// The little sketch beside each Tutor feedback option: "3x = 12", then a line
/// of working marked the way that option marks it.
fn mark_picture(ui: &mut egui::Ui, kind: &str, on: bool, pal: &Pal) {
    let (rect, _) = ui.allocate_exact_size(vec2(150.0, 64.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 6.0, pal.card_hi);
    let col = if on { pal.text } else { pal.faint };
    let hand = egui::FontId::new(17.0, egui::FontFamily::Name("serif-regular".into()));
    p.text(pos2(rect.left() + 18.0, rect.top() + 20.0), Align2::LEFT_CENTER, "3x = 12", hand.clone(), col);
    let second = if kind == "errors" { "x = 36" } else { "x = 4" };
    let g = p.layout_no_wrap(second.into(), hand, col);
    let w = g.size().x;
    p.galley(pos2(rect.left() + 18.0, rect.top() + 36.0), g, col);
    let mx = rect.left() + 18.0 + w + 16.0;
    let my = rect.top() + 45.0;
    let a = if on { 1.0 } else { 0.35 };
    match kind {
        "errors" => {
            let red = pal.red.gamma_multiply(a);
            let pts: Vec<Pos2> = (0..=20).map(|i| pos2(rect.left() + 16.0 + i as f32 * (w + 4.0) / 20.0, rect.top() + 57.0 + (i as f32 * 0.9).sin() * 1.0)).collect();
            p.line(pts, Stroke::new(1.8, red));
            p.line_segment([pos2(mx - 5.0, my - 5.0), pos2(mx + 5.0, my + 5.0)], Stroke::new(1.8, red));
            p.line_segment([pos2(mx - 5.0, my + 5.0), pos2(mx + 5.0, my - 5.0)], Stroke::new(1.8, red));
        }
        "ticks" => {
            p.line(vec![pos2(mx - 6.0, my), pos2(mx - 2.0, my + 4.5), pos2(mx + 7.0, my - 6.0)], Stroke::new(2.0, pal.accent.gamma_multiply(a)));
        }
        _ => {
            let pts: Vec<Pos2> = (0..=18).map(|i| {
                let t = 0.6 + i as f32 / 18.0 * 4.6;
                pos2(mx + 6.0 * t.cos(), my + 6.0 * t.sin())
            }).collect();
            p.line(pts, Stroke::new(1.8, pal.accent.gamma_multiply(a)));
        }
    }
}

impl App {
    pub fn settings_page_v2(&mut self, ui: &mut egui::Ui, pal: &Pal) {
        let (_, title, _) = SETTINGS_SECTIONS[self.settings_section.min(SETTINGS_SECTIONS.len() - 1)];
        ui.label(egui::RichText::new(title).font(serif(TEXT_3XL)).color(pal.text));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(section_description(title)).font(sans(15.5)).color(pal.muted));
        ui.add_space(8.0);
        let mut changed = false;
        match title {
            "General" => {
                let mut h = self.lib.settings.handedness.to_lowercase();
                Self::row(ui, "Handedness", "Which side the sidebar prefers, so your palm never covers it.", pal, |ui| {
                    changed |= seg_values(ui, &[("right", "Right"), ("left", "Left")], &mut h, pal);
                });
                self.lib.settings.handedness = if h == "left" { "Left".into() } else { "Right".into() };
            }
            "Theme" => {
                ui.add_space(18.0);
                let mut pick: Option<&str> = None;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    for (id, label) in THEMES {
                        if theme_tile(ui, id, label, self.lib.settings.theme == id, pal) {
                            pick = Some(id);
                        }
                    }
                });
                if let Some(id) = pick {
                    self.lib.settings.theme = id.into();
                    self.lib.settings.dark = self.lib.settings.is_dark();
                    App::style(ui.ctx(), id);
                    changed = true;
                }
                let mut inv = self.lib.settings.invert_images;
                Self::row(ui, "Invert images in dark mode", "Flip black-and-white images and PDFs to light-on-dark so they don't glare in a dark theme. Colour photos are left untouched.", pal, |ui| {
                    changed |= toggle(ui, &mut inv, pal);
                });
                self.lib.settings.invert_images = inv;
            }
            "Paper & layout" => {
                let s = &mut self.lib.settings;
                let mut mode = if s.page_mode { "page".to_string() } else { "canvas".to_string() };
                Self::row(ui, "New page layout", "Infinite canvas to sprawl, or a fixed paper sheet with real edges.", pal, |ui| {
                    changed |= seg_values(ui, &[("canvas", "Infinite"), ("page", "Paper")], &mut mode, pal);
                });
                s.page_mode = mode == "page";
                if s.page_mode {
                    let mut asp = s.page_aspect.clone();
                    Self::row(ui, "Aspect ratio", "Sheet proportions for fixed pages.", pal, |ui| {
                        changed |= seg_values(ui, &ASPECTS, &mut asp, pal);
                    });
                    s.page_aspect = asp;
                    if s.page_aspect != "square" {
                        let mut o = s.page_orientation.clone();
                        Self::row(ui, "Orientation", "", pal, |ui| {
                            changed |= seg_values(ui, &[("portrait", "Portrait"), ("landscape", "Landscape")], &mut o, pal);
                        });
                        s.page_orientation = o;
                    }
                }
                ui.add_space(22.0);
                ui.label(egui::RichText::new("Background").font(semibold(16.0)).color(pal.text));
                ui.label(egui::RichText::new("Default ruling pattern for new pages.").font(sans(14.0)).color(pal.muted));
                ui.add_space(10.0);
                let mut pick = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                    for kind in Paper::SETTINGS_ORDER {
                        if paper_tile(ui, kind, s.default_background == kind, pal) {
                            pick = Some(kind);
                        }
                    }
                });
                if let Some(k) = pick {
                    s.default_background = k;
                    changed = true;
                }
                let mut align = s.align_text;
                Self::row(ui, "Align text to lines", "Typed text sits on the ruling instead of floating between the lines. Has no effect on blank paper.", pal, |ui| {
                    changed |= toggle(ui, &mut align, pal);
                });
                s.align_text = align;
                let mut snap = s.snap_grid;
                Self::row(ui, "Snap objects to grid", "Align text boxes, tables, graphs, and code blocks as you move them.", pal, |ui| {
                    changed |= toggle(ui, &mut snap, pal);
                });
                s.snap_grid = snap;
            }
            "Pen & stylus" => {
                let s = &mut self.lib.settings;
                ui.add_space(22.0);
                ui.label(egui::RichText::new("Stroke stabilization").font(semibold(16.0)).color(pal.text));
                ui.label(egui::RichText::new("Smooths jittery hands. Heavier values feel laggier.").font(sans(14.0)).color(pal.muted));
                ui.add_space(8.0);
                let mut v = s.stroke_stabilization.round();
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(200.0);
                    let r = ui.add(egui::Slider::new(&mut v, 0.0..=100.0).step_by(1.0).show_value(false));
                    changed |= r.changed();
                    ui.label(egui::RichText::new(format!("{}%", v as i32)).font(semibold(15.0)).color(pal.text));
                });
                // scale under the slider: Off, Recommended (at 35 %), Max
                let r = ui.available_rect_before_wrap();
                let track_w = (r.width() - 90.0).max(200.0);
                let (lab, _) = ui.allocate_exact_size(vec2(r.width(), 20.0), Sense::hover());
                let p = ui.painter();
                p.text(pos2(lab.left(), lab.center().y), Align2::LEFT_CENTER, "Off", sans(13.0), pal.faint);
                p.text(pos2(lab.left() + track_w * RECOMMENDED_STABILIZATION / 100.0, lab.center().y), Align2::CENTER_CENTER, "Recommended", sans(13.0), pal.faint);
                p.text(pos2(lab.left() + track_w, lab.center().y), Align2::RIGHT_CENTER, "Max", sans(13.0), pal.faint);
                s.stroke_stabilization = v;
                group_label(ui, "Pen buttons", pal);
                let mut lower = s.lower_button.clone();
                Self::row(ui, "Lower button", "Hold the pen's barrel button to switch tools for as long as it's held, then snap back. Most two-button styli report their lower button here.", pal, |ui| {
                    changed |= dropdown(ui, "lower-button", &mut lower, &BUTTON_ACTIONS);
                });
                s.lower_button = lower;
                let mut upper = s.upper_button.clone();
                Self::row(ui, "Upper button", "The pen's eraser channel: the upper button on most two-button styli, and the tail on flip-to-erase pens. Set it to Eraser if you erase by flipping your pen over.", pal, |ui| {
                    changed |= dropdown(ui, "upper-button", &mut upper, &BUTTON_ACTIONS);
                });
                s.upper_button = upper;
                ui.add_space(14.0);
                let (lo, up) = (s.lower_button.clone(), s.upper_button.clone());
                egui::CollapsingHeader::new(egui::RichText::new("Troubleshoot pen buttons").font(medium(15.0)).color(pal.text)).id_salt("pen-troubleshoot").show(ui, |ui| {
                    ui.label(egui::RichText::new("Test your pen").font(semibold(16.0)).color(pal.text));
                    ui.label(egui::RichText::new("Hold a button on your stylus near the screen. If nothing appears here, your pen's buttons aren't reaching the app at all.").font(sans(14.0)).color(pal.muted));
                    ui.add_space(8.0);
                    let (held, lower_held, upper_held) = ui.input(|i| {
                        let pt = &i.pointer;
                        let l = pt.button_down(egui::PointerButton::Secondary);
                        let u = pt.button_down(egui::PointerButton::Middle);
                        (pt.is_moving() || l || u, l, u)
                    });
                    egui::Frame::new().fill(pal.card_hi).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let name = |a: &str| BUTTON_ACTIONS.iter().find(|b| b.0 == a).map(|b| b.1).unwrap_or("Nothing");
                        let (status, action) = if lower_held {
                            ("Lower button held".to_string(), Some(name(&lo)))
                        } else if upper_held {
                            ("Upper button held".to_string(), Some(name(&up)))
                        } else if held {
                            ("Pen detected, no button held".to_string(), None)
                        } else {
                            ("Waiting for a pen…".to_string(), None)
                        };
                        ui.label(egui::RichText::new(status).font(semibold(15.0)).color(pal.text));
                        if let Some(a) = action {
                            ui.label(egui::RichText::new(format!("→ {a}")).font(medium(14.0)).color(pal.accent));
                        } else if !held {
                            ui.label(egui::RichText::new("Hover your stylus near the screen and hold one of its buttons.").font(sans(14.0)).color(pal.muted));
                        }
                        let buttons = (lower_held as u8) * 2 + (upper_held as u8) * 4;
                        ui.label(egui::RichText::new(format!("pointerType: pen · buttons: {buttons}")).font(egui::FontId::monospace(12.5)).color(pal.faint));
                    });
                    ui.ctx().request_repaint();
                });
            }
            "Gestures & touch" => {
                let s = &mut self.lib.settings;
                let mut scr = s.scribble_erase;
                Self::row(ui, "Scribble to erase", "Scribble back-and-forth over elements with a pen or fountain pen to delete them.", pal, |ui| {
                    changed |= toggle(ui, &mut scr, pal);
                });
                s.scribble_erase = scr;
                if s.scribble_erase {
                    let mut sens = s.scribble_sensitivity.clone();
                    Self::row(ui, "Erase sensitivity", "How readily a scribble erases ink.", pal, |ui| {
                        changed |= seg_values(ui, &[("less", "Less"), ("standard", "Standard"), ("more", "More")], &mut sens, pal);
                    });
                    s.scribble_sensitivity = sens;
                }
                let mut sb = s.scroll_behavior.clone();
                Self::row(ui, "Scroll behaviour", "What two-finger scroll and the wheel do on canvas.", pal, |ui| {
                    changed |= seg_values(ui, &[("zoom", "Zoom"), ("pan", "Pan")], &mut sb, pal);
                });
                s.scroll_behavior = sb;
            }
            "Tutor & recognition" => {
                let s = &mut self.lib.settings;
                let mut conv = s.conversion_enabled;
                Self::row(ui, "Handwriting recognition", "Reads your handwriting, and powers search, summaries, titles and practice questions.", pal, |ui| {
                    changed |= toggle(ui, &mut conv, pal);
                });
                if conv != s.conversion_enabled {
                    s.conversion_enabled = conv;
                    self.tutor_dirty_at = Some(0.0);
                }
                let on = self.lib.settings.conversion_enabled;
                ui.add_space(22.0);
                ui.label(egui::RichText::new("Tutor feedback").font(semibold(16.0)).color(pal.text));
                ui.label(egui::RichText::new(if on { "What the tutor draws on your working. Asking still works with all of these off." } else { "Needs handwriting recognition, which is off." }).font(sans(14.0)).color(pal.muted));
                ui.add_space(10.0);
                let s = &mut self.lib.settings;
                let opts: [(&str, &str, &str); 3] = [("errors", "Error detection", "underlines and crosses mistakes"), ("ticks", "Correctness indicators", "ticks working that checks out"), ("checking", "Tutor thinking", "a turning ring while it checks")];
                ui.add_enabled_ui(on, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
                        for (key, label, hint) in opts {
                            let mut v = match key {
                                "errors" => s.tutor_underline_errors,
                                "ticks" => s.correctness_mode,
                                _ => s.tutor_show_checking,
                            };
                            let resp = egui::Frame::new().fill(pal.card).stroke(Stroke::new(1.0, if v { pal.accent } else { pal.card_line })).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                                ui.set_width(150.0);
                                ui.set_max_width(150.0);
                                ui.vertical(|ui| {
                                    mark_picture(ui, key, v && on, pal);
                                    ui.add_space(6.0);
                                    if ui.checkbox(&mut v, egui::RichText::new(label).font(semibold(14.0)).color(pal.text)).changed() {
                                        changed = true;
                                    }
                                    ui.add(egui::Label::new(egui::RichText::new(hint).font(sans(13.0)).color(pal.muted)).wrap());
                                });
                            });
                            if resp.response.interact(Sense::click()).clicked() {
                                v = !v;
                                changed = true;
                            }
                            match key {
                                "errors" => s.tutor_underline_errors = v,
                                "ticks" => s.correctness_mode = v,
                                _ => s.tutor_show_checking = v,
                            }
                        }
                    });
                });
                s.tutor_enabled = s.tutor_underline_errors || s.correctness_mode || s.tutor_show_checking;
                // which AI reads the handwriting is chosen in Connections
                let powered = provider_name(&s.ai_provider);
                let mut open_conn = false;
                Self::row(ui, "Powered by", &format!("{powered}. Choose Claude or ChatGPT, signed in with your own plan, in Connections."), pal, |ui| {
                    open_conn = ui.button("Connections…").clicked();
                });
                if open_conn {
                    self.settings_section = 8;
                }
                let mut teach = false;
                Self::row(ui, "Teach the on-device reader", "Write a few of your own symbols so the offline reader learns your handwriting.", pal, |ui| {
                    teach = ui.button("Teach…").clicked();
                });
                group_label(ui, "How to ask", pal);
                let s = &mut self.lib.settings;
                let mut dt = s.double_tap_ask;
                Self::row(ui, "Double-tap to ask", "Double-tap your math with a finger or mouse to ask the tutor about it; double-tap empty canvas for a general question. The pen never triggers it.", pal, |ui| {
                    changed |= toggle(ui, &mut dt, pal);
                });
                s.double_tap_ask = dt;
                let mut ht = s.hold_to_ask;
                Self::row(ui, "Hold to ask", "Press and hold still on your math with a finger or mouse to open the tutor; hold on empty canvas for a general question. The pen never triggers it.", pal, |ui| {
                    changed |= toggle(ui, &mut ht, pal);
                });
                s.hold_to_ask = ht;
                if teach {
                    self.show_teach = true;
                    self.settings_open = false;
                }
            }
            "Connections" => changed |= self.connections_page(ui, pal),
            _ => {
                // Keyboard shortcuts, Account and About keep their existing pages
                self.settings_page_rest(ui, pal, title);
            }
        }
        if changed {
            self.dirty_save = Some(now_ms());
        }
    }

    /// Connections: the AI that powers OpenDerive, signed in with the person's own plan through the
    /// app they already use (Claude Code for Claude, Codex for ChatGPT — the T3 Code way). One
    /// card per app, a status chip, steps to connect, "Check now", and Disconnect with a
    /// confirmation.
    fn connections_page(&mut self, ui: &mut egui::Ui, pal: &Pal) -> bool {
        let mut changed = false;
        let claude = self.claude.lock().ok().and_then(|g| g.clone());
        let codex = self.codex.lock().ok().and_then(|g| g.clone());
        let current = self.lib.settings.ai_provider.clone();
        let mut use_it: Option<&str> = None;
        let mut check = false;
        ui.add_space(16.0);
        // (id, name, tagline, installed, signed in, who)
        let cards: [(&str, &str, &str, Option<bool>, String); 2] = [
            (
                "claude_code",
                "Claude",
                "Use your Claude plan, through your Claude Code login.",
                claude.as_ref().and_then(|s| s.cli_path.as_ref().map(|_| s.logged_in)),
                claude.as_ref().map(|s| if s.email.is_empty() { s.plan_label() } else { format!("{} · {}", s.plan_label(), s.email) }).unwrap_or_default(),
            ),
            (
                "chatgpt",
                "ChatGPT",
                "Use your ChatGPT plan, through your Codex login.",
                codex.as_ref().and_then(|s| s.cli_path.as_ref().map(|_| s.logged_in)),
                codex.as_ref().map(|s| if s.method.is_empty() { "Signed in with Codex".to_string() } else { format!("Signed in with {} through Codex", s.method) }).unwrap_or_default(),
            ),
        ];
        let checking = claude.is_none() || codex.is_none();
        // Refresh this pane when OpenDerive comes back to the foreground while an app is still
        // waiting to be connected: signing in happens in Terminal and the browser, so coming
        // back shows the new state by itself.
        let focused = ui.input(|i| i.viewport().focused.unwrap_or(true));
        let waiting = cards.iter().any(|c| c.3 != Some(true));
        if focused && !self.was_focused && waiting && !checking {
            check = true;
        }
        self.was_focused = focused;
        for (id, name, tagline, state, who) in cards {
            let in_use = current == id;
            egui::Frame::new().fill(pal.card).stroke(Stroke::new(1.0, if in_use { pal.accent } else { pal.card_line })).corner_radius(12.0).inner_margin(18.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                    ui.painter().rect_filled(r, 8.0, pal.card_hi);
                    line_icon(ui.painter(), "sparkle", r.center(), 15.0, if in_use { pal.accent } else { pal.muted });
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(name).font(semibold(16.0)).color(pal.text));
                            if in_use && state == Some(true) {
                                egui::Frame::new().fill(pal.card_hi).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                                    ui.label(egui::RichText::new("✓ Powering OpenDerive").font(medium(12.5)).color(pal.accent));
                                });
                            }
                        });
                        let meta = if state == Some(true) { who.clone() } else { tagline.to_string() };
                        ui.label(egui::RichText::new(meta).font(sans(14.0)).color(pal.muted));
                    });
                    if state == Some(true) {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if in_use {
                                if ui.add_enabled(self.provider_confirm.as_deref() != Some(id), egui::Button::new("Disconnect")).clicked() {
                                    self.provider_confirm = Some(id.to_string());
                                }
                            } else if ui.add(egui::Button::new(egui::RichText::new(format!("Use {name}")).color(pal.accent_text)).fill(pal.accent)).clicked() {
                                use_it = Some(id);
                            }
                        });
                    }
                });
                if state == Some(true) && in_use {
                    ui.add_space(10.0);
                    // model for this app
                    if id == "claude_code" {
                        let mut model = self.lib.settings.claude_model.clone();
                        let models = [("claude-sonnet-5-5", "Claude Sonnet 5.5"), ("claude-opus-5-5", "Claude Opus 5.5"), ("claude-haiku-5-5", "Claude Haiku 5.5"), ("claude-fable-5-2", "Claude Fable 5.2")];
                        Self::row(ui, "Model", "The Claude model that reads your handwriting and tutors.", pal, |ui| {
                            changed |= dropdown(ui, "claude-model", &mut model, &models);
                        });
                        self.lib.settings.claude_model = model;
                    } else {
                        let list = crate::codex_cli::models();
                        let opts: Vec<(&str, &str)> = list.iter().map(|m| (m.as_str(), m.as_str())).collect();
                        let mut model = self.lib.settings.codex_model.clone();
                        if !list.contains(&model) {
                            model = list[0].clone();
                            changed = true;
                        }
                        Self::row(ui, "Model", "The ChatGPT model that reads your handwriting and tutors, from the models Codex offers your plan.", pal, |ui| {
                            changed |= dropdown(ui, "codex-model", &mut model, &opts);
                        });
                        self.lib.settings.codex_model = model;
                    }
                    if self.provider_confirm.as_deref() == Some(id) {
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new(format!("OpenDerive will stop sending your writing to {name}. You stay signed in to {} for everything else.", if id == "chatgpt" { "Codex" } else { "Claude Code" })).font(medium(14.5)).color(pal.text));
                        ui.label(egui::RichText::new("Until you connect again, OpenDerive reads handwriting with its built-in reader on this Mac.").font(sans(13.5)).color(pal.muted));
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                self.provider_confirm = None;
                            }
                            if ui.add(egui::Button::new(egui::RichText::new("Disconnect").color(pal.red))).clicked() {
                                use_it = Some("offline");
                            }
                        });
                    }
                } else if state == Some(false) {
                    ui.add_space(12.0);
                    let app = if id == "chatgpt" { "Codex" } else { "Claude Code" };
                    let steps = [format!("Sign in to {app} with your {name} account"), "Finish signing in in your browser".to_string(), "Come back here".to_string()];
                    for (k, label) in steps.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                            let cur = k == 0;
                            ui.painter().circle_filled(r.center(), 11.0, if cur { pal.accent } else { pal.card_hi });
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, (k + 1).to_string(), semibold(12.5), if cur { pal.accent_text } else { pal.muted });
                            ui.label(egui::RichText::new(label).font(if cur { semibold(15.0) } else { sans(15.0) }).color(if cur { pal.text } else { pal.muted }));
                        });
                        if k == 0 {
                            ui.horizontal(|ui| {
                                ui.add_space(32.0);
                                if ui.add(egui::Button::new(egui::RichText::new(format!("Sign in to {app}")).color(pal.accent_text)).fill(pal.accent)).clicked() {
                                    if id == "chatgpt" {
                                        crate::codex_cli::open_login_terminal();
                                    } else {
                                        crate::claude_cli::open_login_terminal();
                                    }
                                }
                            });
                        }
                        if k == 2 {
                            ui.horizontal(|ui| {
                                ui.add_space(32.0);
                                ui.label(egui::RichText::new("This pane updates when you check.").font(sans(13.5)).color(pal.muted));
                                if ui.button("⟳ Check now").clicked() {
                                    check = true;
                                }
                            });
                        }
                        ui.add_space(4.0);
                    }
                } else if state.is_none() {
                    ui.add_space(8.0);
                    let why = if id == "chatgpt" { "Codex isn't installed on this Mac. Install it from openai.com/codex, then come back." } else { "Claude Code isn't installed on this Mac. Install it from claude.com/code, then come back." };
                    ui.label(egui::RichText::new(if checking { "Checking…" } else { why }).font(sans(14.0)).color(pal.muted));
                    if !checking {
                        let (label, url) = if id == "chatgpt" { ("Get Codex", "https://openai.com/codex") } else { ("Get Claude Code", "https://claude.com/product/claude-code") };
                        if ui.button(label).clicked() {
                            if let Err(e) = open_external(url) {
                                self.toast(e);
                            }
                        }
                    }
                }
            });
            ui.add_space(12.0);
        }
        // other ways: an Anthropic API key, or only the built-in reader
        group_label(ui, "Other ways", pal);
        let mut key = self.lib.settings.claude_key.clone();
        Self::row(ui, "Anthropic API key", "Pay per use instead of a plan. From console.anthropic.com; stored on this Mac only.", pal, |ui| {
            if ui.add_enabled(!key.trim().is_empty() && current != "api_key", egui::Button::new("Use key")).clicked() {
                use_it = Some("api_key");
            }
            changed |= ui.add(egui::TextEdit::singleline(&mut key).password(true).hint_text("sk-ant-…").desired_width(220.0)).changed();
        });
        self.lib.settings.claude_key = key;
        Self::row(ui, "Built-in reader only", "No AI: OpenDerive reads handwriting on this Mac with its own reader. Works offline, but reads real handwriting far less well.", pal, |ui| {
            if ui.add_enabled(current != "offline", egui::Button::new("Use built-in reader")).clicked() {
                use_it = Some("offline");
            }
        });
        if check {
            self.refresh_claude_status();
            self.refresh_codex_status();
        }
        if let Some(p) = use_it {
            self.lib.settings.ai_provider = p.into();
            self.provider_confirm = None;
            self.tutor_dirty_at = Some(0.0);
            changed = true;
            self.toast(format!("{} now reads your handwriting", provider_name(p)));
        }
        changed
    }

    pub fn refresh_codex_status(&self) {
        let slot = self.codex.clone();
        if let Ok(mut g) = slot.lock() {
            *g = None;
        }
        std::thread::spawn(move || {
            let st = crate::codex_cli::status();
            if let Ok(mut g) = slot.lock() {
                *g = Some(st);
            }
        });
    }

    pub fn row(ui: &mut egui::Ui, label: &str, desc: &str, pal: &Pal, control: impl FnOnce(&mut egui::Ui)) {
        App::settings_row_pub(ui, label, desc, pal, control);
    }
}
