/// Axis-aligned rectangle in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }
}

/// Computed pill position and dimensions in both physical pixels and DIPs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PillGeometry {
    pub x: i32,
    pub y: i32,
    pub width_px: i32,
    pub height_px: i32,
    pub width_dip: f32,
    pub height_dip: f32,
    pub corner_radius_dip: f32,
}

const COLLAPSED_WIDTH_DIP: f32 = 148.0;
const COLLAPSED_HEIGHT_DIP: f32 = 32.0;
const COLLAPSED_RADIUS_DIP: f32 = 16.0;

const EXPANDED_WIDTH_DIP: f32 = 320.0;
const EXPANDED_HEIGHT_DIP: f32 = 76.0;
const EXPANDED_RADIUS_DIP: f32 = 18.0;

const TOP_MARGIN_DIP: f32 = 10.0;

/// Converts DIPs to physical pixels at the given DPI (96 = 100%, 144 = 150%).
pub fn dip_to_px(dip: f32, dpi: u32) -> i32 {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    (dip * (safe_dpi as f32 / 96.0)).round() as i32
}

/// Computes the top-centre pill geometry for a monitor rect and DPI.
pub fn compute_pill_geometry(monitor: Rect, dpi: u32, expanded: bool) -> PillGeometry {
    let (width_dip, height_dip, corner_radius_dip) = if expanded {
        (EXPANDED_WIDTH_DIP, EXPANDED_HEIGHT_DIP, EXPANDED_RADIUS_DIP)
    } else {
        (
            COLLAPSED_WIDTH_DIP,
            COLLAPSED_HEIGHT_DIP,
            COLLAPSED_RADIUS_DIP,
        )
    };

    let width_px = dip_to_px(width_dip, dpi);
    let height_px = dip_to_px(height_dip, dpi);
    let top_margin_px = dip_to_px(TOP_MARGIN_DIP, dpi);

    let x = monitor.left + (monitor.width() - width_px) / 2;
    let y = monitor.top + top_margin_px;

    PillGeometry {
        x,
        y,
        width_px,
        height_px,
        width_dip,
        height_dip,
        corner_radius_dip,
    }
}

/// Returns true when a window rectangle covers the entire monitor rectangle.
pub fn is_rect_covering_monitor(window: Rect, monitor: Rect) -> bool {
    if monitor.width() <= 0 || monitor.height() <= 0 {
        return false;
    }
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

/// Returns true for Windows desktop/taskbar shell window classes that should not
/// be treated as fullscreen user apps.
pub fn is_shell_desktop_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

/// Combines notification-state and foreground-geometry checks.
pub fn should_hide_for_fullscreen(quns_fullscreen: bool, foreground_covers_monitor: bool) -> bool {
    quns_fullscreen || foreground_covers_monitor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_geometry_scales_cleanly_at_100_and_150_percent() {
        let monitor = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };

        let g100 = compute_pill_geometry(monitor, 96, false);
        assert_eq!(g100.width_px, 148);
        assert_eq!(g100.height_px, 32);
        assert_eq!(g100.x, (1920 - 148) / 2);
        assert_eq!(g100.y, 10);

        let g150 = compute_pill_geometry(monitor, 144, false);
        assert_eq!(g150.width_px, 222);
        assert_eq!(g150.height_px, 48);
        assert_eq!(g150.x, (1920 - 222) / 2);
        assert_eq!(g150.y, 15);

        let expanded150 = compute_pill_geometry(monitor, 144, true);
        assert_eq!(expanded150.width_px, 480);
        assert_eq!(expanded150.height_px, 114);
        assert_eq!(expanded150.x, (1920 - 480) / 2);
        assert_eq!(expanded150.y, 15);
    }

    #[test]
    fn fullscreen_rect_detection_handles_exact_overscan_and_partial() {
        let monitor = Rect {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };

        assert!(is_rect_covering_monitor(monitor, monitor));
        assert!(is_rect_covering_monitor(
            Rect {
                left: -8,
                top: -8,
                right: 2568,
                bottom: 1448,
            },
            monitor
        ));
        assert!(!is_rect_covering_monitor(
            Rect {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1392,
            },
            monitor
        ));
    }

    #[test]
    fn shell_desktop_classes_are_ignored() {
        assert!(is_shell_desktop_class("Progman"));
        assert!(is_shell_desktop_class("WorkerW"));
        assert!(is_shell_desktop_class("Shell_TrayWnd"));
        assert!(!is_shell_desktop_class("Chrome_WidgetWin_1"));
    }
}
