//! Window buttons (close / minimise / zoom) centred on OpenDerive's top bar. The vertical centre
//! is given in points; anything that isn't finite or lies outside 0..=120 is rejected.

/// Largest accepted centre, in points.
pub const CENTER_Y_MAX: f64 = 120.0;
/// OpenDerive's top bar is 60 pt tall, so the buttons sit on its middle line.
pub const CENTER_Y: f64 = 30.0;
/// Left inset of the close button, in points.
pub const INSET_X: f64 = 16.0;

/// Finite and within 0..=120, otherwise an error message.
pub fn validate_center_y(y: f64) -> Result<f64, String> {
    if !y.is_finite() || !(0.0..=CENTER_Y_MAX).contains(&y) {
        return Err("center_y must be a finite value between 0 and 120".into());
    }
    Ok(y)
}

#[cfg(target_os = "macos")]
pub fn center_buttons(frame: &eframe::Frame, center_y: f64, inset_x: f64) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSPoint, NSRect};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(center_y) = validate_center_y(center_y) else { return };
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::AppKit(ak) = handle.as_raw() else { return };
    // SAFETY: the view pointer comes from the live window handle on the main thread; every
    // object is checked for null before it's messaged, and only standard AppKit selectors are used.
    unsafe {
        let view = ak.ns_view.as_ptr() as *mut AnyObject;
        let window: *mut AnyObject = msg_send![view, window];
        if window.is_null() {
            return;
        }
        let buttons: [*mut AnyObject; 3] = [msg_send![window, standardWindowButton: 0usize], msg_send![window, standardWindowButton: 1usize], msg_send![window, standardWindowButton: 2usize]];
        if buttons.iter().any(|b| b.is_null()) {
            return;
        }
        let parent: *mut AnyObject = msg_send![buttons[0], superview];
        if parent.is_null() {
            return;
        }
        let container: *mut AnyObject = msg_send![parent, superview];
        if container.is_null() {
            return;
        }
        let close: NSRect = msg_send![buttons[0], frame];
        let mini: NSRect = msg_send![buttons[1], frame];
        let spacing = (mini.origin.x - close.origin.x).max(close.size.width + 4.0);
        let top = (center_y - close.size.height / 2.0).max(0.0);
        let bar_h = close.size.height + top;
        let win: NSRect = msg_send![window, frame];
        let mut bar: NSRect = msg_send![container, frame];
        if (bar.size.height - bar_h).abs() > 0.5 || (bar.origin.y - (win.size.height - bar_h)).abs() > 0.5 {
            bar.size.height = bar_h;
            bar.origin.y = win.size.height - bar_h;
            let _: () = msg_send![container, setFrame: bar];
        }
        for (i, b) in buttons.iter().enumerate() {
            let r: NSRect = msg_send![*b, frame];
            let x = inset_x + i as f64 * spacing;
            if (r.origin.x - x).abs() > 0.5 {
                let _: () = msg_send![*b, setFrameOrigin: NSPoint::new(x, r.origin.y)];
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn center_buttons(_frame: &eframe::Frame, _center_y: f64, _inset_x: f64) {}

#[cfg(test)]
mod tests {
    #[test]
    fn center_y_rule() {
        assert!(super::validate_center_y(30.0).is_ok());
        assert!(super::validate_center_y(0.0).is_ok());
        assert!(super::validate_center_y(120.0).is_ok());
        assert!(super::validate_center_y(120.5).is_err());
        assert!(super::validate_center_y(-1.0).is_err());
        assert!(super::validate_center_y(f64::NAN).is_err());
    }
}
