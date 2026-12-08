//! Pen-button tool switching and scribble-to-erase (Settings → Pen & stylus → Pen buttons;
//! Settings → Gestures & touch → Scribble to erase).

use crate::app::Tool;
use crate::model::*;

/// The tool a held pen button switches to (Eraser / Cursor / Lasso / Pan / None).
pub fn pen_button_tool(action: &str) -> Option<Tool> {
    match action {
        "eraser" => Some(Tool::Eraser),
        "lasso" => Some(Tool::Lasso),
        "cursor" | "pan" => Some(Tool::Hand),
        _ => None,
    }
}

/// Reversals a scribble needs for Erase sensitivity Less / Standard / More.
pub fn reversals_needed(sensitivity: &str) -> usize {
    match sensitivity {
        "less" => 6,
        "more" => 3,
        _ => 4,
    }
}

/// Elements a back-and-forth scribble covers, or None when the stroke isn't a scribble.
/// A scribble reverses along its main direction at least `reversals_needed` times (wobbles under
/// 6 px don't count), its path is at least 2.5× its extent, and it must cover existing ink:
/// an element counts when at least half of its box lies under the scribble.
pub fn scribble_targets(pts: &[Pt], elements: &[Element], sensitivity: &str) -> Option<Vec<u64>> {
    if pts.len() < 8 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let (w, h) = (x1 - x0, y1 - y0);
    if w < 12.0 && h < 12.0 {
        return None;
    }
    let horizontal = w >= h;
    let coord = |p: &Pt| if horizontal { p.x } else { p.y };
    let mut reversals = 0;
    let mut dir = 0.0f32;
    let mut anchor = coord(&pts[0]);
    for p in &pts[1..] {
        let c = coord(p);
        let d = c - anchor;
        if d.abs() >= 6.0 {
            let s = d.signum();
            if dir != 0.0 && s != dir {
                reversals += 1;
            }
            dir = s;
            anchor = c;
        }
    }
    let path: f32 = pts.windows(2).map(|q| ((q[1].x - q[0].x).powi(2) + (q[1].y - q[0].y).powi(2)).sqrt()).sum();
    if reversals < reversals_needed(sensitivity) || path < 2.5 * w.max(h) {
        return None;
    }
    let ids: Vec<u64> = elements
        .iter()
        .filter(|e| matches!(e.kind, ElementKind::Stroke { .. } | ElementKind::Shape { .. } | ElementKind::Text { .. }))
        .filter(|e| {
            let b = e.bounds();
            let ix = (b.right().min(x1) - b.x.max(x0)).max(0.0);
            let iy = (b.bottom().min(y1) - b.y.max(y0)).max(0.0);
            ix * iy >= 0.5 * (b.w.max(1.0) * b.h.max(1.0))
        })
        .map(|e| e.id)
        .collect();
    if ids.is_empty() { None } else { Some(ids) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32) -> Pt {
        Pt { x, y, p: 0.5, t: 0.0 }
    }

    #[test]
    fn scribble_over_a_word_erases_it() {
        let word = Element::new(100.0, 100.0, ElementKind::Stroke { pts: vec![pt(100.0, 100.0), pt(140.0, 110.0)], style: PenStyle::Pen, color: [0, 0, 0, 255], width: 2.7 });
        let mut s = vec![];
        for k in 0..6 {
            s.push(pt(if k % 2 == 0 { 90.0 } else { 150.0 }, 98.0 + k as f32 * 3.0));
            s.push(pt(120.0, 99.0 + k as f32 * 3.0));
        }
        assert_eq!(scribble_targets(&s, &[word.clone()], "standard"), Some(vec![word.id]));
        // a straight line isn't a scribble
        let line: Vec<Pt> = (0..20).map(|i| pt(90.0 + i as f32 * 3.0, 105.0)).collect();
        assert_eq!(scribble_targets(&line, &[word], "more"), None);
    }

    #[test]
    fn sensitivity_levels() {
        assert_eq!(reversals_needed("less"), 6);
        assert_eq!(reversals_needed("standard"), 4);
        assert_eq!(reversals_needed("more"), 3);
        assert!(pen_button_tool("none").is_none());
        assert_eq!(pen_button_tool("eraser"), Some(Tool::Eraser));
        // external links: allowed schemes only
        assert!(crate::settings_ui::allowed_external("https://openai.com/codex"));
        assert!(crate::settings_ui::allowed_external("mailto:a@b.c"));
        assert!(!crate::settings_ui::allowed_external("file:///etc/passwd"));
        assert!(!crate::settings_ui::allowed_external("javascript:alert(1)"));
        // window appearance follows the theme
        assert_eq!(crate::app::window_theme("sepia"), eframe::egui::SystemTheme::Light);
        assert_eq!(crate::app::window_theme("high-contrast"), eframe::egui::SystemTheme::Dark);
    }
}
