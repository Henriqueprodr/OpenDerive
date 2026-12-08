//! Saving before the window closes. Closing the window saves the library first. If the save
//! fails or takes longer than the flush budget, the window stays open; from the second failed
//! attempt on, OpenDerive asks "Your latest notes may not be saved. Close this window anyway?"
//! with "Close anyway" / "Keep open".

use crate::app::App;
use crate::model::now_ms;
use eframe::egui;

/// How long a close attempt waits to be acknowledged.
pub const CLOSE_ACK_MS: f64 = 1500.0;
/// Budget for the save once a close attempt is acknowledged.
pub const CLOSE_FLUSH_BUDGET_MS: f64 = 4500.0;
/// The "Close anyway?" prompt appears from this many failed attempts on.
pub const PROMPT_AFTER_FAILURES: u32 = 2;

pub const PROMPT_MESSAGE: &str = "Your latest notes may not be saved. Close this window anyway?";

/// What to do after a failed close attempt number `failures` (1-based).
pub fn should_prompt(failures: u32) -> bool {
    failures >= PROMPT_AFTER_FAILURES
}

impl App {
    /// Called every frame: when the window is asked to close, save first.
    pub fn guard_close(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() {
            return;
        }
        let asked = ctx.input(|i| i.viewport().close_requested());
        if asked && !self.allow_close {
            let t0 = now_ms();
            let res = self.lib.save_checked();
            let slow = now_ms() - t0 > CLOSE_FLUSH_BUDGET_MS;
            match res {
                Ok(()) if !slow => {
                    self.dirty_save = None;
                    self.close_failures = 0;
                }
                other => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.close_failures += 1;
                    self.close_reason = if other.is_err() { "OpenDerive couldn't save".into() } else { "OpenDerive is still saving".into() };
                    if should_prompt(self.close_failures) {
                        self.close_prompt = true;
                    } else {
                        let why = other.err().unwrap_or_default();
                        self.toast(format!("Your notes couldn't be saved{}. Close again to decide.", if why.is_empty() { String::new() } else { format!(" ({why})") }));
                    }
                }
            }
        }
        if self.close_prompt {
            let pal = self.pal();
            let mut close = false;
            let mut keep = false;
            egui::Window::new(self.close_reason.clone()).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
                ui.label(egui::RichText::new(PROMPT_MESSAGE).color(pal.text));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    keep = ui.button("Keep open").clicked();
                    close = ui.add(egui::Button::new(egui::RichText::new("Close anyway").color(pal.red))).clicked();
                });
            });
            if keep {
                self.close_prompt = false;
            }
            if close {
                self.close_prompt = false;
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prompt_from_second_failure() {
        assert!(!super::should_prompt(1));
        assert!(super::should_prompt(2));
        assert!(super::should_prompt(3));
        assert_eq!(super::CLOSE_ACK_MS + super::CLOSE_FLUSH_BUDGET_MS, 6000.0);
    }
}
