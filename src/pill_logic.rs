use std::path::PathBuf;

use crate::recent_files::format_size;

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
const COLLAPSED_NEWS_WIDTH_DIP: f32 = 180.0;
const COLLAPSED_HEIGHT_DIP: f32 = 32.0;
const COLLAPSED_RADIUS_DIP: f32 = 16.0;
pub const POPUP_WIDTH_DIP: f32 = 300.0;
pub const POPUP_HEIGHT_DIP: f32 = 54.0;
pub const POPUP_RADIUS_DIP: f32 = 20.0;
pub const THIN_LINE_WIDTH_DIP: f32 = 116.0;
pub const THIN_LINE_HEIGHT_DIP: f32 = 6.0;
pub const THIN_TOP_MARGIN_DIP: f32 = 10.0;

const EXPANDED_WIDTH_DIP: f32 = 360.0;
const EXPANDED_HEADER_DIP: f32 = 38.0;
const EXPANDED_ROW_HEIGHT_DIP: f32 = 42.0;
const EXPANDED_EMPTY_HEIGHT_DIP: f32 = 82.0;
const EXPANDED_BOTTOM_PAD_DIP: f32 = 10.0;
const EXPANDED_TIDY_FOOTER_DIP: f32 = 42.0;
const EXPANDED_RADIUS_DIP: f32 = 18.0;

pub const MAX_RECENT_FILES: usize = 5;
pub const MAX_TIDY_VISIBLE: usize = 6;
pub const RECENT_LIST_TOP_DIP: f32 = EXPANDED_HEADER_DIP;
pub const RECENT_ROW_HEIGHT_DIP: f32 = EXPANDED_ROW_HEIGHT_DIP;

pub const SLOW_PC_HEIGHT_DIP: f32 = 358.0;
pub const SLOW_MEM_TOP_DIP: f32 = 94.0;
pub const SLOW_CPU_TOP_DIP: f32 = 212.0;
pub const SLOW_ROW_HEIGHT_DIP: f32 = 32.0;

pub const EJECT_HEIGHT_DIP: f32 = 308.0;
pub const EJECT_DRIVES_TOP_DIP: f32 = 42.0;
pub const EJECT_DRIVE_ROW_HEIGHT_DIP: f32 = 28.0;
pub const EJECT_BLOCKER_ROW_HEIGHT_DIP: f32 = 36.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EjectLayout {
    pub drives_top: f32,
    pub visible_drives: usize,
    pub status_top: f32,
    pub status_bottom: f32,
    pub blockers_top: f32,
    pub footer_top: f32,
}

pub fn eject_layout(drive_count: usize) -> EjectLayout {
    let visible_drives = drive_count.min(4);
    let rows = visible_drives.max(1) as f32;
    let drives_bottom = EJECT_DRIVES_TOP_DIP + rows * EJECT_DRIVE_ROW_HEIGHT_DIP;
    let status_top = drives_bottom + 4.0;
    let status_bottom = status_top + 30.0;
    let blockers_top = status_bottom + 2.0;
    EjectLayout {
        drives_top: EJECT_DRIVES_TOP_DIP,
        visible_drives,
        status_top,
        status_bottom,
        blockers_top,
        footer_top: EJECT_HEIGHT_DIP - 40.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillTab {
    Recent,
    TidyUp,
    SlowPc,
    Eject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TidyAction {
    MoveToReview,
    Undo,
    Rescan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlowPcHit {
    CloseMemoryRow(usize),
    CloseCpuRow(usize),
    ConfirmClose,
    CancelClose,
    Refresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EjectHit {
    EjectDrive(usize),
    FindWithAdmin,
    CloseBlocker(usize),
    ConfirmClose,
    CancelClose,
}

const TOP_MARGIN_DIP: f32 = 10.0;

pub const AMBER_ACCENT_RGB: (f32, f32, f32) = (0.96, 0.62, 0.04);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PillPalette {
    pub bg: Rgba,
    pub bg_hover: Rgba,
    pub border: Rgba,
    pub divider: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub tab_active_bg: Rgba,
    pub tab_active_text: Rgba,
    pub row_hover_bg: Rgba,
    pub btn_bg: Rgba,
    pub btn_disabled_bg: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub danger_bg: Rgba,
    pub danger_text: Rgba,
}

pub fn relative_luminance(rgb: (f32, f32, f32)) -> f32 {
    0.2126 * rgb.0 + 0.7152 * rgb.1 + 0.0722 * rgb.2
}

/// Picks dark or light text so labels on top of an accent-filled control always stay readable.
pub fn contrast_text_on_color(rgb: (f32, f32, f32)) -> Rgba {
    if relative_luminance(rgb) > 0.45 {
        Rgba {
            r: 0.08,
            g: 0.09,
            b: 0.11,
            a: 1.0,
        }
    } else {
        Rgba {
            r: 0.98,
            g: 0.98,
            b: 0.99,
            a: 1.0,
        }
    }
}

/// Resolves high-contrast colors for Dark or Light theme, with optional real glass tint.
pub fn resolve_palette_glass(
    is_light: bool,
    accent_rgb: (f32, f32, f32),
    glass_enabled: bool,
) -> PillPalette {
    let accent = Rgba {
        r: accent_rgb.0.clamp(0.0, 1.0),
        g: accent_rgb.1.clamp(0.0, 1.0),
        b: accent_rgb.2.clamp(0.0, 1.0),
        a: 1.0,
    };
    let accent_text = contrast_text_on_color((accent.r, accent.g, accent.b));
    let danger_bg = Rgba {
        r: 0.84,
        g: 0.22,
        b: 0.22,
        a: 0.90,
    };
    let danger_text = Rgba {
        r: 0.99,
        g: 0.99,
        b: 0.99,
        a: 1.0,
    };

    if is_light {
        PillPalette {
            bg: Rgba {
                r: 0.95,
                g: 0.96,
                b: 0.98,
                a: if glass_enabled { 0.82 } else { 0.98 },
            },
            bg_hover: Rgba {
                r: 0.96,
                g: 0.97,
                b: 0.99,
                a: if glass_enabled { 0.86 } else { 0.99 },
            },
            border: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.16,
            },
            divider: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.08,
            },
            text_primary: Rgba {
                r: 0.10,
                g: 0.11,
                b: 0.14,
                a: 1.0,
            },
            text_secondary: Rgba {
                r: 0.34,
                g: 0.37,
                b: 0.42,
                a: 1.0,
            },
            tab_active_bg: Rgba {
                r: 0.10,
                g: 0.11,
                b: 0.14,
                a: 0.92,
            },
            tab_active_text: Rgba {
                r: 0.98,
                g: 0.98,
                b: 0.99,
                a: 1.0,
            },
            row_hover_bg: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.06,
            },
            btn_bg: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.09,
            },
            btn_disabled_bg: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.04,
            },
            accent,
            accent_text,
            danger_bg,
            danger_text,
        }
    } else {
        PillPalette {
            bg: Rgba {
                r: 0.05,
                g: 0.07,
                b: 0.10,
                a: if glass_enabled { 0.58 } else { 0.98 },
            },
            bg_hover: Rgba {
                r: 0.06,
                g: 0.08,
                b: 0.11,
                a: if glass_enabled { 0.60 } else { 0.99 },
            },
            border: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.20,
            },
            divider: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: if glass_enabled { 0.12 } else { 0.08 },
            },
            text_primary: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            text_secondary: Rgba {
                r: 0.86,
                g: 0.89,
                b: 0.94,
                a: 1.0,
            },
            tab_active_bg: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.94,
            },
            tab_active_text: Rgba {
                r: 0.08,
                g: 0.10,
                b: 0.14,
                a: 1.0,
            },
            row_hover_bg: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.09,
            },
            btn_bg: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: if glass_enabled { 0.16 } else { 0.12 },
            },
            btn_disabled_bg: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.05,
            },
            accent,
            accent_text,
            danger_bg,
            danger_text,
        }
    }
}

/// Convenience wrapper for solid-mode palette.
#[allow(dead_code)]
pub fn resolve_palette(is_light: bool, accent_rgb: (f32, f32, f32)) -> PillPalette {
    resolve_palette_glass(is_light, accent_rgb, false)
}

/// Converts DIPs to physical pixels at the given DPI (96 = 100%, 144 = 150%).
pub fn dip_to_px(dip: f32, dpi: u32) -> i32 {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    (dip * (safe_dpi as f32 / 96.0)).round() as i32
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopupEvent {
    DownloadFinished { name: String, path: PathBuf },
    UsbDrivePlugged { letter: char, label: String },
}

pub fn should_show_popup(
    popups_enabled: bool,
    hidden_for_fullscreen: bool,
    pill_expanded: bool,
) -> bool {
    popups_enabled && !hidden_for_fullscreen && !pill_expanded
}

pub fn hit_test_popup_action(x_dip: f32, y_dip: f32) -> bool {
    (224.0..=288.0).contains(&x_dip) && (12.0..=42.0).contains(&y_dip)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosedPillNews {
    SafeToUnplug(char),
    NewDownload(String),
    SpaceToFree(u64),
}

pub fn resolve_closed_pill_news(
    safe_unplug: Option<char>,
    new_download: Option<&str>,
    tidy_free_bytes: u64,
) -> Option<ClosedPillNews> {
    if let Some(ch) = safe_unplug {
        return Some(ClosedPillNews::SafeToUnplug(ch));
    }
    if let Some(name) = new_download.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(ClosedPillNews::NewDownload(name.to_string()));
    }
    if tidy_free_bytes > 0 {
        return Some(ClosedPillNews::SpaceToFree(tidy_free_bytes));
    }
    None
}

pub fn format_closed_pill_label(news: Option<&ClosedPillNews>) -> String {
    match news {
        Some(ClosedPillNews::SafeToUnplug(ch)) => format!("Safe to unplug {ch}:"),
        Some(ClosedPillNews::NewDownload(name)) => format!("New: {name}"),
        Some(ClosedPillNews::SpaceToFree(bytes)) if *bytes > 0 => {
            format!("{} to tidy", format_size(*bytes))
        }
        _ => "Helper Pill".to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollapsedMode {
    Normal,
    ThinLine,
}

pub fn resolve_collapsed_mode(
    has_maximized_on_monitor: bool,
    pointer_hovering: bool,
) -> CollapsedMode {
    if has_maximized_on_monitor && !pointer_hovering {
        CollapsedMode::ThinLine
    } else {
        CollapsedMode::Normal
    }
}

/// Computes the top-centre pill geometry for a monitor rect, DPI, tab, item count, and size scale.
pub fn compute_pill_geometry_scaled(
    monitor: Rect,
    dpi: u32,
    expanded: bool,
    tab: PillTab,
    item_count: usize,
    size_scale: f32,
) -> PillGeometry {
    compute_pill_geometry_with_mode(
        monitor,
        dpi,
        expanded,
        tab,
        item_count,
        size_scale,
        CollapsedMode::Normal,
    )
}

/// Computes the top-centre pill geometry, including thin-line collapsed mode when a window is maximised.
pub fn compute_pill_geometry_with_mode(
    monitor: Rect,
    dpi: u32,
    expanded: bool,
    tab: PillTab,
    item_count: usize,
    size_scale: f32,
    collapsed_mode: CollapsedMode,
) -> PillGeometry {
    compute_pill_geometry_full(
        monitor,
        dpi,
        expanded,
        tab,
        item_count,
        size_scale,
        collapsed_mode,
        false,
    )
}

pub fn compute_pill_geometry_full(
    monitor: Rect,
    dpi: u32,
    expanded: bool,
    tab: PillTab,
    item_count: usize,
    size_scale: f32,
    collapsed_mode: CollapsedMode,
    has_news: bool,
) -> PillGeometry {
    compute_pill_geometry_with_popup(
        monitor,
        dpi,
        expanded,
        tab,
        item_count,
        size_scale,
        collapsed_mode,
        has_news,
        false,
    )
}

pub fn compute_pill_geometry_with_popup(
    monitor: Rect,
    dpi: u32,
    expanded: bool,
    tab: PillTab,
    item_count: usize,
    size_scale: f32,
    collapsed_mode: CollapsedMode,
    has_news: bool,
    popup_active: bool,
) -> PillGeometry {
    let (width_dip, height_dip, corner_radius_dip) = if expanded {
        match tab {
            PillTab::Recent => {
                let clamped = item_count.min(MAX_RECENT_FILES);
                let h = if clamped == 0 {
                    EXPANDED_EMPTY_HEIGHT_DIP
                } else {
                    EXPANDED_HEADER_DIP
                        + (clamped as f32 * EXPANDED_ROW_HEIGHT_DIP)
                        + EXPANDED_BOTTOM_PAD_DIP
                };
                (EXPANDED_WIDTH_DIP, h, EXPANDED_RADIUS_DIP)
            }
            PillTab::TidyUp => {
                let clamped = item_count.min(MAX_TIDY_VISIBLE);
                let body_h = if clamped == 0 {
                    42.0
                } else {
                    clamped as f32 * EXPANDED_ROW_HEIGHT_DIP
                };
                let h = EXPANDED_HEADER_DIP + body_h + EXPANDED_TIDY_FOOTER_DIP;
                (EXPANDED_WIDTH_DIP, h, EXPANDED_RADIUS_DIP)
            }
            PillTab::SlowPc => (EXPANDED_WIDTH_DIP, SLOW_PC_HEIGHT_DIP, EXPANDED_RADIUS_DIP),
            PillTab::Eject => (EXPANDED_WIDTH_DIP, EJECT_HEIGHT_DIP, EXPANDED_RADIUS_DIP),
        }
    } else if popup_active {
        (POPUP_WIDTH_DIP, POPUP_HEIGHT_DIP, POPUP_RADIUS_DIP)
    } else if collapsed_mode == CollapsedMode::ThinLine {
        (
            THIN_LINE_WIDTH_DIP,
            THIN_LINE_HEIGHT_DIP,
            THIN_LINE_HEIGHT_DIP / 2.0,
        )
    } else {
        (
            if has_news {
                COLLAPSED_NEWS_WIDTH_DIP
            } else {
                COLLAPSED_WIDTH_DIP
            },
            COLLAPSED_HEIGHT_DIP,
            COLLAPSED_RADIUS_DIP,
        )
    };

    let s = if size_scale > 0.0 { size_scale } else { 1.0 };
    let eff_dpi = (dpi.max(96) as f32 * s).round() as u32;
    let width_px = dip_to_px(width_dip, eff_dpi);
    let height_px = dip_to_px(height_dip, eff_dpi);
    let margin_dip = if !expanded && !popup_active && collapsed_mode == CollapsedMode::ThinLine {
        THIN_TOP_MARGIN_DIP
    } else {
        TOP_MARGIN_DIP
    };
    let top_margin_px = dip_to_px(margin_dip, dpi);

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

/// Convenience wrapper at 1.0x size scale.
pub fn compute_pill_geometry_for_tab(
    monitor: Rect,
    dpi: u32,
    expanded: bool,
    tab: PillTab,
    item_count: usize,
) -> PillGeometry {
    compute_pill_geometry_scaled(monitor, dpi, expanded, tab, item_count, 1.0)
}

/// Convenience wrapper for Recent tab geometry.
pub fn compute_pill_geometry_for_items(
    monitor: Rect,
    dpi: u32,
    expanded: bool,
    item_count: usize,
) -> PillGeometry {
    compute_pill_geometry_for_tab(monitor, dpi, expanded, PillTab::Recent, item_count)
}

/// Convenience wrapper for collapsed/default geometry.
#[allow(dead_code)]
pub fn compute_pill_geometry(monitor: Rect, dpi: u32, expanded: bool) -> PillGeometry {
    compute_pill_geometry_for_items(monitor, dpi, expanded, 0)
}

/// Hit-tests the expanded header tab buttons (`Recent`, `Tidy-up`, `Slow PC`, `Eject`).
pub fn hit_test_tab_bar(x_dip: f32, y_dip: f32) -> Option<PillTab> {
    if !(6.0..=32.0).contains(&y_dip) {
        return None;
    }
    if (30.0..=96.0).contains(&x_dip) {
        Some(PillTab::Recent)
    } else if (100.0..=172.0).contains(&x_dip) {
        Some(PillTab::TidyUp)
    } else if (176.0..=250.0).contains(&x_dip) {
        Some(PillTab::SlowPc)
    } else if (254.0..=322.0).contains(&x_dip) {
        Some(PillTab::Eject)
    } else {
        None
    }
}

/// Hit-tests per-drive Eject buttons, "Find what's using it", and Close buttons on the Eject tab.
pub fn hit_test_eject(
    x_dip: f32,
    y_dip: f32,
    drive_count: usize,
    blocker_count: usize,
    can_find_with_admin: bool,
    has_pending_close: bool,
) -> Option<EjectHit> {
    let layout = eject_layout(drive_count);

    if layout.visible_drives > 0
        && (276.0..=348.0).contains(&x_dip)
        && y_dip >= layout.drives_top
    {
        let idx = ((y_dip - layout.drives_top) / EJECT_DRIVE_ROW_HEIGHT_DIP).floor() as usize;
        if idx < layout.visible_drives
            && y_dip < layout.drives_top + (layout.visible_drives as f32) * EJECT_DRIVE_ROW_HEIGHT_DIP
        {
            return Some(EjectHit::EjectDrive(idx));
        }
    }

    if can_find_with_admin {
        if blocker_count == 0
            && (16.0..=186.0).contains(&x_dip)
            && (layout.blockers_top + 4.0..=layout.blockers_top + 32.0).contains(&y_dip)
        {
            return Some(EjectHit::FindWithAdmin);
        }
        if blocker_count > 0
            && !has_pending_close
            && (16.0..=186.0).contains(&x_dip)
            && (layout.footer_top..=EJECT_HEIGHT_DIP - 10.0).contains(&y_dip)
        {
            return Some(EjectHit::FindWithAdmin);
        }
    }

    let visible_blockers = blocker_count.min(3);
    if visible_blockers > 0 && (288.0..=348.0).contains(&x_dip) && y_dip >= layout.blockers_top {
        let idx = ((y_dip - layout.blockers_top) / EJECT_BLOCKER_ROW_HEIGHT_DIP).floor() as usize;
        if idx < visible_blockers
            && y_dip < layout.blockers_top + (visible_blockers as f32) * EJECT_BLOCKER_ROW_HEIGHT_DIP
        {
            return Some(EjectHit::CloseBlocker(idx));
        }
    }

    let footer_top = layout.footer_top;
    let footer_bottom = EJECT_HEIGHT_DIP - 10.0;
    if has_pending_close && (footer_top..=footer_bottom).contains(&y_dip) {
        if (200.0..=274.0).contains(&x_dip) {
            return Some(EjectHit::ConfirmClose);
        }
        if (280.0..=348.0).contains(&x_dip) {
            return Some(EjectHit::CancelClose);
        }
    }

    None
}

/// Hit-tests Close buttons and confirmation/refresh controls on the Slow PC tab.
pub fn hit_test_slow_pc(
    x_dip: f32,
    y_dip: f32,
    mem_count: usize,
    cpu_count: usize,
    has_pending_close: bool,
) -> Option<SlowPcHit> {
    if (288.0..=348.0).contains(&x_dip) {
        if y_dip >= SLOW_MEM_TOP_DIP {
            let idx = ((y_dip - SLOW_MEM_TOP_DIP) / SLOW_ROW_HEIGHT_DIP).floor() as usize;
            if idx < mem_count.min(3) && y_dip < SLOW_MEM_TOP_DIP + 3.0 * SLOW_ROW_HEIGHT_DIP {
                return Some(SlowPcHit::CloseMemoryRow(idx));
            }
        }
        if y_dip >= SLOW_CPU_TOP_DIP {
            let idx = ((y_dip - SLOW_CPU_TOP_DIP) / SLOW_ROW_HEIGHT_DIP).floor() as usize;
            if idx < cpu_count.min(3) && y_dip < SLOW_CPU_TOP_DIP + 3.0 * SLOW_ROW_HEIGHT_DIP {
                return Some(SlowPcHit::CloseCpuRow(idx));
            }
        }
    }

    let footer_top = SLOW_PC_HEIGHT_DIP - 40.0;
    let footer_bottom = SLOW_PC_HEIGHT_DIP - 10.0;
    if (footer_top..=footer_bottom).contains(&y_dip) {
        if has_pending_close {
            if (200.0..=274.0).contains(&x_dip) {
                return Some(SlowPcHit::ConfirmClose);
            }
            if (280.0..=348.0).contains(&x_dip) {
                return Some(SlowPcHit::CancelClose);
            }
        } else if (12.0..=104.0).contains(&x_dip) {
            return Some(SlowPcHit::Refresh);
        }
    }

    None
}

/// Hit-tests the Tidy-up footer action buttons.
pub fn hit_test_tidy_action(x_dip: f32, y_dip: f32, pill_height_dip: f32) -> Option<TidyAction> {
    let footer_top = pill_height_dip - EXPANDED_TIDY_FOOTER_DIP + 4.0;
    let footer_bottom = pill_height_dip - 8.0;
    if y_dip < footer_top || y_dip > footer_bottom {
        return None;
    }
    if (12.0..=172.0).contains(&x_dip) {
        Some(TidyAction::MoveToReview)
    } else if (180.0..=262.0).contains(&x_dip) {
        Some(TidyAction::Undo)
    } else if (270.0..=348.0).contains(&x_dip) {
        Some(TidyAction::Rescan)
    } else {
        None
    }
}

/// Returns the index of the recent-file row at `y_dip`, if within bounds.
pub fn hit_test_recent_file_row(y_dip: f32, item_count: usize) -> Option<usize> {
    if item_count == 0 || y_dip < RECENT_LIST_TOP_DIP {
        return None;
    }
    let idx = ((y_dip - RECENT_LIST_TOP_DIP) / RECENT_ROW_HEIGHT_DIP).floor() as usize;
    if idx < item_count.min(MAX_RECENT_FILES) {
        Some(idx)
    } else {
        None
    }
}

/// Returns the index of the tidy-up row at `y_dip`, if within bounds.
pub fn hit_test_tidy_row(y_dip: f32, item_count: usize) -> Option<usize> {
    if item_count == 0 || y_dip < RECENT_LIST_TOP_DIP {
        return None;
    }
    let idx = ((y_dip - RECENT_LIST_TOP_DIP) / RECENT_ROW_HEIGHT_DIP).floor() as usize;
    if idx < item_count.min(MAX_TIDY_VISIBLE) {
        Some(idx)
    } else {
        None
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

        let expanded150 = compute_pill_geometry_for_items(monitor, 144, true, 3);
        let expected_h_dip = EXPANDED_HEADER_DIP + 3.0 * EXPANDED_ROW_HEIGHT_DIP + EXPANDED_BOTTOM_PAD_DIP;
        assert_eq!(expanded150.width_px, 540);
        assert_eq!(expanded150.height_px, dip_to_px(expected_h_dip, 144));
        assert_eq!(expanded150.x, (1920 - 540) / 2);
        assert_eq!(expanded150.y, 15);
    }

    #[test]
    fn maximized_window_shrinks_closed_pill_to_thin_line_and_hover_restores() {
        let monitor = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        assert_eq!(resolve_collapsed_mode(true, false), CollapsedMode::ThinLine);
        assert_eq!(resolve_collapsed_mode(true, true), CollapsedMode::Normal);
        assert_eq!(resolve_collapsed_mode(false, false), CollapsedMode::Normal);

        let thin = compute_pill_geometry_with_mode(
            monitor,
            96,
            false,
            PillTab::Recent,
            0,
            1.0,
            CollapsedMode::ThinLine,
        );
        assert_eq!(thin.width_px, 116);
        assert_eq!(thin.height_px, 6);
        assert_eq!(thin.y, 10);

        let normal = compute_pill_geometry_with_mode(
            monitor,
            96,
            false,
            PillTab::Recent,
            0,
            1.0,
            CollapsedMode::Normal,
        );
        assert_eq!(normal.width_px, 148);
        assert_eq!(normal.height_px, 32);
        assert_eq!(normal.y, 10);
    }

    #[test]
    fn closed_pill_news_formats_only_when_news_exists() {
        assert_eq!(format_closed_pill_label(None), "Helper Pill");
        assert_eq!(
            resolve_closed_pill_news(None, None, 0),
            None
        );

        let dl = resolve_closed_pill_news(None, Some("invoice.pdf"), 500_000);
        assert_eq!(
            format_closed_pill_label(dl.as_ref()),
            "New: invoice.pdf"
        );

        let eject = resolve_closed_pill_news(Some('M'), Some("invoice.pdf"), 500_000);
        assert_eq!(
            format_closed_pill_label(eject.as_ref()),
            "Safe to unplug M:"
        );

        let space = resolve_closed_pill_news(None, None, 284 * 1024 * 1024);
        assert_eq!(
            format_closed_pill_label(space.as_ref()),
            "284.0 MB to tidy"
        );
    }

    #[test]
    fn popup_respects_setting_fullscreen_expanded_and_hit_test() {
        assert!(should_show_popup(true, false, false));
        assert!(!should_show_popup(false, false, false));
        assert!(!should_show_popup(true, true, false));
        assert!(!should_show_popup(true, false, true));

        assert!(hit_test_popup_action(250.0, 27.0));
        assert!(!hit_test_popup_action(100.0, 27.0));

        let monitor = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let pg = compute_pill_geometry_with_popup(
            monitor,
            96,
            false,
            PillTab::Recent,
            0,
            1.0,
            CollapsedMode::ThinLine,
            false,
            true,
        );
        assert_eq!(pg.width_px, 300);
        assert_eq!(pg.height_px, 54);
        assert_eq!(pg.y, 10);
    }

    #[test]
    fn hit_test_tab_bar_and_tidy_actions() {
        assert_eq!(hit_test_tab_bar(50.0, 18.0), Some(PillTab::Recent));
        assert_eq!(hit_test_tab_bar(130.0, 18.0), Some(PillTab::TidyUp));
        assert_eq!(hit_test_tab_bar(210.0, 18.0), Some(PillTab::SlowPc));
        assert_eq!(hit_test_tab_bar(290.0, 18.0), Some(PillTab::Eject));
        assert_eq!(hit_test_tab_bar(340.0, 18.0), None);

        assert_eq!(
            hit_test_eject(300.0, 50.0, 2, 0, false, false),
            Some(EjectHit::EjectDrive(0))
        );
        assert_eq!(
            hit_test_eject(300.0, 78.0, 2, 0, false, false),
            Some(EjectHit::EjectDrive(1))
        );
        let layout = eject_layout(2);
        assert_eq!(
            hit_test_eject(100.0, layout.blockers_top + 10.0, 2, 0, true, false),
            Some(EjectHit::FindWithAdmin)
        );
        assert_eq!(
            hit_test_eject(100.0, layout.footer_top + 10.0, 2, 1, true, false),
            Some(EjectHit::FindWithAdmin)
        );
        assert_eq!(
            hit_test_eject(310.0, layout.blockers_top + 10.0, 2, 2, false, false),
            Some(EjectHit::CloseBlocker(0))
        );

        assert_eq!(
            hit_test_slow_pc(310.0, SLOW_MEM_TOP_DIP + 10.0, 3, 3, false),
            Some(SlowPcHit::CloseMemoryRow(0))
        );
        assert_eq!(
            hit_test_slow_pc(310.0, SLOW_CPU_TOP_DIP + 40.0, 3, 3, false),
            Some(SlowPcHit::CloseCpuRow(1))
        );
        assert_eq!(
            hit_test_slow_pc(230.0, SLOW_PC_HEIGHT_DIP - 20.0, 3, 3, true),
            Some(SlowPcHit::ConfirmClose)
        );

        let h = 200.0;
        assert_eq!(hit_test_tidy_action(80.0, 175.0, h), Some(TidyAction::MoveToReview));
        assert_eq!(hit_test_tidy_action(210.0, 175.0, h), Some(TidyAction::Undo));
        assert_eq!(hit_test_tidy_action(300.0, 175.0, h), Some(TidyAction::Rescan));
        assert_eq!(hit_test_tidy_action(80.0, 100.0, h), None);
    }

    #[test]
    fn hit_test_recent_rows_respects_header_and_count() {
        assert_eq!(hit_test_recent_file_row(10.0, 3), None);
        assert_eq!(hit_test_recent_file_row(RECENT_LIST_TOP_DIP + 5.0, 3), Some(0));
        assert_eq!(
            hit_test_recent_file_row(RECENT_LIST_TOP_DIP + RECENT_ROW_HEIGHT_DIP + 2.0, 3),
            Some(1)
        );
        assert_eq!(
            hit_test_recent_file_row(RECENT_LIST_TOP_DIP + 3.0 * RECENT_ROW_HEIGHT_DIP + 1.0, 3),
            None
        );
        assert_eq!(hit_test_recent_file_row(RECENT_LIST_TOP_DIP + 5.0, 0), None);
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

    #[test]
    fn palette_keeps_text_readable_across_themes_and_accents() {
        let dark = resolve_palette(false, AMBER_ACCENT_RGB);
        assert!(
            relative_luminance((dark.text_primary.r, dark.text_primary.g, dark.text_primary.b))
                > 0.8
        );
        assert!(relative_luminance((dark.bg.r, dark.bg.g, dark.bg.b)) < 0.2);

        let light = resolve_palette(true, AMBER_ACCENT_RGB);
        assert!(
            relative_luminance((light.text_primary.r, light.text_primary.g, light.text_primary.b))
                < 0.2
        );
        assert!(relative_luminance((light.bg.r, light.bg.g, light.bg.b)) > 0.8);

        let on_bright = contrast_text_on_color((0.96, 0.85, 0.20));
        assert!(on_bright.r < 0.2);
        let on_dark = contrast_text_on_color((0.10, 0.25, 0.65));
        assert!(on_dark.r > 0.9);
    }
}
