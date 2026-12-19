//! Display size detection and UI scale.
//!
//! The UI is drawn on a 1280x720 baseline. On a kiosk screen Reel fills the
//! whole display and scales the UI by height / 720, so a 1080p panel shows the
//! same layout at 1.5x and a 1440p panel at 2x. The scale is applied through
//! Slint's own SLINT_SCALE_FACTOR override instead of winit's, so it works the
//! same on X11 and on a native macOS dev window.
//!
//! A virtual machine on macOS can change the guest display size after boot
//! (for example when the VM window goes fullscreen). `query` is therefore
//! also called again by a watcher that resizes the window when the screen
//! changes.

/// Parse a `WxH` size string.
pub fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.trim().split_once(['x', 'X'])?;
    let w: u32 = w.trim().parse().ok()?;
    let h: u32 = h.trim().parse().ok()?;
    (w > 0 && h > 0).then_some((w, h))
}

/// Parse the text of `xrandr --query`.
///
/// First try the geometry of a connected output (`1920x1200+0+0`). Some
/// drivers report no connected output (for example the fbdev fallback); then
/// use the `current W x H` field of the `Screen` line.
pub fn parse_xrandr(text: &str) -> Option<(u32, u32)> {
    for line in text.lines() {
        if !line.contains(" connected") {
            continue;
        }
        for token in line.split_whitespace() {
            if let Some((size, _)) = token.split_once('+') {
                if size.contains('x') {
                    if let Some(found) = parse_size(size) {
                        return Some(found);
                    }
                }
            }
        }
    }
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("Screen ") else { continue };
        if !rest.contains(':') {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for (i, token) in tokens.iter().enumerate() {
            if *token == "current" && i + 3 < tokens.len() && tokens[i + 2] == "x" {
                let h: String = tokens[i + 3].chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Some(found) = parse_size(&format!("{}x{}", tokens[i + 1], h)) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// Parse the text of `xdpyinfo` (the `dimensions:  WxH pixels` line).
pub fn parse_xdpyinfo(text: &str) -> Option<(u32, u32)> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("dimensions:") {
            let token = rest.split_whitespace().next()?;
            return parse_size(token);
        }
    }
    None
}

/// Ask the X server for the real screen size. Returns `None` on a desktop
/// without `xrandr` or `xdpyinfo` (for example a native macOS dev run).
pub fn query() -> Option<(u32, u32)> {
    if let Ok(out) = std::process::Command::new("xrandr").arg("--query").output() {
        if out.status.success() {
            if let Some(size) = parse_xrandr(&String::from_utf8_lossy(&out.stdout)) {
                return Some(size);
            }
        }
    }
    if let Ok(out) = std::process::Command::new("xdpyinfo").output() {
        if out.status.success() {
            if let Some(size) = parse_xdpyinfo(&String::from_utf8_lossy(&out.stdout)) {
                return Some(size);
            }
        }
    }
    None
}

/// The UI scale for a screen. The UI keeps a 720-unit tall canvas at every
/// size; the width follows the screen's aspect ratio.
pub fn scale_for(width: u32, height: u32) -> f32 {
    let _ = width;
    let s = (height as f32 / 720.0).clamp(1.0, 8.0);
    (s * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_strings() {
        assert_eq!(parse_size("1920x1080"), Some((1920, 1080)));
        assert_eq!(parse_size("1280X720"), Some((1280, 720)));
        assert_eq!(parse_size("0x720"), None);
        assert_eq!(parse_size("wide"), None);
    }

    #[test]
    fn xrandr_connected_output() {
        let text = "Screen 0: minimum 320 x 200, current 1920 x 1200, maximum 8192 x 8192\n\
                    Virtual-1 connected primary 1920x1200+0+0 (normal left inverted right x axis y axis) 0mm x 0mm\n\
                       1920x1200     60.00*+\n";
        assert_eq!(parse_xrandr(text), Some((1920, 1200)));
    }

    #[test]
    fn xrandr_no_connected_output_uses_screen_line() {
        let text = "Screen 0: minimum 1 x 1, current 2560 x 1600, maximum 8192 x 8192\n\
                    Virtual-1 connected (normal left inverted right x axis y axis)\n";
        assert_eq!(parse_xrandr(text), Some((2560, 1600)));
    }

    #[test]
    fn xrandr_garbage() {
        assert_eq!(parse_xrandr("Can't open display"), None);
    }

    #[test]
    fn xdpyinfo_dimensions() {
        let text = "name of display:    :0\n\
                    version number:    11.0\n\
                    default screen number:    0\n\
                    screen #0:\n\
                      dimensions:    2880x1800 pixels (508x317 millimeters)\n";
        assert_eq!(parse_xdpyinfo(text), Some((2880, 1800)));
    }

    #[test]
    fn scales_by_height() {
        assert_eq!(scale_for(1280, 720), 1.0);
        assert_eq!(scale_for(1920, 1080), 1.5);
        assert_eq!(scale_for(2560, 1600), 2.222);
        assert_eq!(scale_for(3840, 2160), 3.0);
        assert_eq!(scale_for(640, 480), 1.0);
    }
}
