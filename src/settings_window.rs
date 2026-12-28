use std::ffi::c_void;
use std::mem::size_of;

use windows::core::w;
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, ValidateRect, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, IsIconic,
    IsWindow, LoadCursorW, PostMessageW, RegisterClassExW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, HICON, IDC_ARROW, SWP_NOZORDER, SW_RESTORE, SW_SHOWNORMAL,
    WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_PAINT,
    WM_SIZE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};

use crate::pill_logic::{dip_to_px, AMBER_ACCENT_RGB};
use crate::settings::{save_settings, Settings};
use crate::settings_ui_logic::{
    apply_segment_selection, cards_for_category, compute_appearance_preview,
    control_rect_for_card, hit_test_settings, next_focus, step_card_value, CardControl,
    FocusTarget, SettingsCategory, SettingsHit, CARD_GAP_DIP, CARD_HEIGHT_DIP, CONTENT_PAD_DIP,
    SIDEBAR_WIDTH_DIP,
};
use crate::shell_ops::{
    get_windows_accent_rgb, is_windows_light_theme, is_windows_transparency_enabled,
    set_start_with_windows,
};

pub const WM_APP_SETTINGS_RELOAD: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 10;
pub const WM_APP_SETTINGS_CLOSED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 11;

static CLASS_REGISTERED: std::sync::Once = std::sync::Once::new();

struct SettingsWinState {
    hwnd: HWND,
    pill_hwnd: HWND,
    dpi: u32,
    settings: Settings,
    category: SettingsCategory,
    focus: FocusTarget,
    _d2d_factory: ID2D1Factory,
    rt: ID2D1HwndRenderTarget,
    _dwrite: IDWriteFactory,
    heading_fmt: IDWriteTextFormat,
    title_fmt: IDWriteTextFormat,
    desc_fmt: IDWriteTextFormat,
    center_fmt: IDWriteTextFormat,
}

impl SettingsWinState {
    unsafe fn new(
        hwnd: HWND,
        pill_hwnd: HWND,
        dpi: u32,
        settings: Settings,
    ) -> windows::core::Result<Self> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1) as u32;
            let h = (rc.bottom - rc.top).max(1) as u32;

            let rt = d2d_factory.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES::default(),
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                },
            )?;
            rt.SetDpi(dpi as f32, dpi as f32);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let heading_fmt = dwrite.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                18.0,
                w!("en-us"),
            )?;
            heading_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            heading_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;

            let title_fmt = dwrite.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.5,
                w!("en-us"),
            )?;
            title_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            title_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            title_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;

            let desc_fmt = dwrite.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                11.5,
                w!("en-us"),
            )?;
            desc_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            desc_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;

            let center_fmt = dwrite.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                11.5,
                w!("en-us"),
            )?;
            center_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            center_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            center_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;

            Ok(Self {
                hwnd,
                pill_hwnd,
                dpi,
                settings,
                category: SettingsCategory::General,
                focus: FocusTarget::Sidebar(SettingsCategory::General),
                _d2d_factory: d2d_factory,
                rt,
                _dwrite: dwrite,
                heading_fmt,
                title_fmt,
                desc_fmt,
                center_fmt,
            })
        }
    }

    fn notify_pill(&self, sync_autorun: bool) {
        if sync_autorun {
            let _ = set_start_with_windows(self.settings.start_with_windows);
        }
        save_settings(&self.settings);
        unsafe {
            let _ = PostMessageW(
                Some(self.pill_hwnd),
                WM_APP_SETTINGS_RELOAD,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }

    fn client_dip_size(&self) -> (f32, f32) {
        unsafe {
            let mut rc = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut rc);
            let scale = 96.0 / self.dpi.max(96) as f32;
            (
                (rc.right - rc.left) as f32 * scale,
                (rc.bottom - rc.top) as f32 * scale,
            )
        }
    }

    unsafe fn draw(&self) {
        unsafe {
            let (w, h) = self.client_dip_size();
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.10,
                g: 0.11,
                b: 0.14,
                a: 1.0,
            }));

            let Ok(sidebar_bg) = self.rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 0.08,
                    g: 0.09,
                    b: 0.11,
                    a: 1.0,
                },
                None,
            ) else {
                let _ = self.rt.EndDraw(None, None);
                return;
            };
            let card_bg = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.14,
                        g: 0.15,
                        b: 0.19,
                        a: 1.0,
                    },
                    None,
                )
                .unwrap();
            let border_brush = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 0.10,
                    },
                    None,
                )
                .unwrap();
            let focus_brush = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: AMBER_ACCENT_RGB.0,
                        g: AMBER_ACCENT_RGB.1,
                        b: AMBER_ACCENT_RGB.2,
                        a: 0.90,
                    },
                    None,
                )
                .unwrap();
            let active_pill_bg = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 0.11,
                    },
                    None,
                )
                .unwrap();
            let seg_bg = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.09,
                        g: 0.10,
                        b: 0.13,
                        a: 1.0,
                    },
                    None,
                )
                .unwrap();
            let text_brush = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.95,
                        g: 0.96,
                        b: 0.98,
                        a: 1.0,
                    },
                    None,
                )
                .unwrap();
            let sub_brush = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.64,
                        g: 0.68,
                        b: 0.74,
                        a: 1.0,
                    },
                    None,
                )
                .unwrap();
            let switch_off_bg = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.25,
                        g: 0.27,
                        b: 0.33,
                        a: 1.0,
                    },
                    None,
                )
                .unwrap();
            let knob_dark = self
                .rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.08,
                        g: 0.09,
                        b: 0.11,
                        a: 1.0,
                    },
                    None,
                )
                .unwrap();

            // Sidebar background
            self.rt.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: SIDEBAR_WIDTH_DIP,
                    bottom: h,
                },
                &sidebar_bg,
            );

            for (i, cat) in SettingsCategory::ALL.iter().enumerate() {
                let top = 20.0 + (i as f32 * 42.0);
                let rect = D2D_RECT_F {
                    left: 12.0,
                    top,
                    right: SIDEBAR_WIDTH_DIP - 12.0,
                    bottom: top + 36.0,
                };
                if *cat == self.category {
                    self.rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 8.0,
                            radiusY: 8.0,
                        },
                        &active_pill_bg,
                    );
                }
                if self.focus == FocusTarget::Sidebar(*cat) {
                    self.rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect,
                            radiusX: 8.0,
                            radiusY: 8.0,
                        },
                        &focus_brush,
                        1.5,
                        None,
                    );
                }
                let lbl: Vec<u16> = cat.title().encode_utf16().collect();
                self.rt.DrawText(
                    &lbl,
                    &self.title_fmt,
                    &D2D_RECT_F {
                        left: 26.0,
                        top: top + 8.0,
                        right: SIDEBAR_WIDTH_DIP - 18.0,
                        bottom: top + 30.0,
                    },
                    if *cat == self.category {
                        &text_brush
                    } else {
                        &sub_brush
                    },
                    Default::default(),
                    Default::default(),
                );
            }

            // Category heading
            let head: Vec<u16> = self.category.title().encode_utf16().collect();
            self.rt.DrawText(
                &head,
                &self.heading_fmt,
                &D2D_RECT_F {
                    left: SIDEBAR_WIDTH_DIP + CONTENT_PAD_DIP,
                    top: 16.0,
                    right: w - CONTENT_PAD_DIP,
                    bottom: 48.0,
                },
                &text_brush,
                Default::default(),
                Default::default(),
            );

            // Setting cards
            let cards = cards_for_category(self.category, &self.settings);
            let card_left = SIDEBAR_WIDTH_DIP + CONTENT_PAD_DIP;
            let card_right = (w - CONTENT_PAD_DIP).max(SIDEBAR_WIDTH_DIP + 280.0);

            for (idx, card) in cards.iter().enumerate() {
                let card_top =
                    CONTENT_PAD_DIP + 36.0 + (idx as f32 * (CARD_HEIGHT_DIP + CARD_GAP_DIP));
                let card_rect = D2D_RECT_F {
                    left: card_left,
                    top: card_top,
                    right: card_right,
                    bottom: card_top + CARD_HEIGHT_DIP,
                };
                let rr = D2D1_ROUNDED_RECT {
                    rect: card_rect,
                    radiusX: 10.0,
                    radiusY: 10.0,
                };
                self.rt.FillRoundedRectangle(&rr, &card_bg);
                if self.focus == FocusTarget::Card(idx) {
                    self.rt.DrawRoundedRectangle(&rr, &focus_brush, 1.5, None);
                } else {
                    self.rt.DrawRoundedRectangle(&rr, &border_brush, 1.0, None);
                }

                let text_right = card_right - 230.0;
                let title_u16: Vec<u16> = card.title.encode_utf16().collect();
                self.rt.DrawText(
                    &title_u16,
                    &self.title_fmt,
                    &D2D_RECT_F {
                        left: card_left + 16.0,
                        top: card_top + 14.0,
                        right: text_right,
                        bottom: card_top + 34.0,
                    },
                    &text_brush,
                    Default::default(),
                    Default::default(),
                );

                let desc_u16: Vec<u16> = card.description.encode_utf16().collect();
                self.rt.DrawText(
                    &desc_u16,
                    &self.desc_fmt,
                    &D2D_RECT_F {
                        left: card_left + 16.0,
                        top: card_top + 37.0,
                        right: text_right,
                        bottom: card_top + CARD_HEIGHT_DIP - 8.0,
                    },
                    &sub_brush,
                    Default::default(),
                    Default::default(),
                );

                match card.control {
                    CardControl::Switch(on) => {
                        let (l, t, r, b) = control_rect_for_card(w, idx, true);
                        let sw_rect = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: l,
                                top: t,
                                right: r,
                                bottom: b,
                            },
                            radiusX: 12.0,
                            radiusY: 12.0,
                        };
                        self.rt.FillRoundedRectangle(
                            &sw_rect,
                            if on { &focus_brush } else { &switch_off_bg },
                        );
                        let knob_x = if on { r - 12.0 } else { l + 12.0 };
                        self.rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 {
                                    x: knob_x,
                                    y: (t + b) / 2.0,
                                },
                                radiusX: 8.5,
                                radiusY: 8.5,
                            },
                            if on { &knob_dark } else { &text_brush },
                        );
                    }
                    CardControl::Segmented { labels, selected } => {
                        let (l, t, r, b) = control_rect_for_card(w, idx, false);
                        self.rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: l,
                                    top: t,
                                    right: r,
                                    bottom: b,
                                },
                                radiusX: 8.0,
                                radiusY: 8.0,
                            },
                            &seg_bg,
                        );
                        let seg_w = (r - l) / labels.len() as f32;
                        for (si, lbl) in labels.iter().enumerate() {
                            let sl = l + si as f32 * seg_w;
                            let sr = sl + seg_w;
                            let srect = D2D_RECT_F {
                                left: sl + 2.0,
                                top: t + 2.0,
                                right: sr - 2.0,
                                bottom: b - 2.0,
                            };
                            if si == selected {
                                self.rt.FillRoundedRectangle(
                                    &D2D1_ROUNDED_RECT {
                                        rect: srect,
                                        radiusX: 6.0,
                                        radiusY: 6.0,
                                    },
                                    &active_pill_bg,
                                );
                            }
                            let u16_lbl: Vec<u16> = lbl.encode_utf16().collect();
                            self.rt.DrawText(
                                &u16_lbl,
                                &self.center_fmt,
                                &srect,
                                if si == selected {
                                    &text_brush
                                } else {
                                    &sub_brush
                                },
                                Default::default(),
                                Default::default(),
                            );
                        }
                    }
                }
            }

            if self.category == SettingsCategory::Appearance {
                let prev_top =
                    CONTENT_PAD_DIP + 36.0 + (cards.len() as f32 * (CARD_HEIGHT_DIP + CARD_GAP_DIP));
                let prev_bottom = prev_top + 100.0;
                let prev_rect = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: card_left,
                        top: prev_top,
                        right: card_right,
                        bottom: prev_bottom,
                    },
                    radiusX: 10.0,
                    radiusY: 10.0,
                };
                self.rt.FillRoundedRectangle(&prev_rect, &card_bg);
                self.rt.DrawRoundedRectangle(&prev_rect, &border_brush, 1.0, None);

                let prev_lbl: Vec<u16> = "Preview".encode_utf16().collect();
                self.rt.DrawText(
                    &prev_lbl,
                    &self.desc_fmt,
                    &D2D_RECT_F {
                        left: card_left + 16.0,
                        top: prev_top + 10.0,
                        right: card_left + 120.0,
                        bottom: prev_top + 28.0,
                    },
                    &sub_brush,
                    Default::default(),
                    Default::default(),
                );

                // Split dark/light sample backdrop so opacity & theme contrast are immediately visible
                let stage_l = card_left + 16.0;
                let stage_r = card_right - 16.0;
                let stage_t = prev_top + 32.0;
                let stage_b = prev_bottom - 12.0;
                let mid_x = (stage_l + stage_r) / 2.0;
                let dark_back = self.rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F { r: 0.14, g: 0.20, b: 0.30, a: 1.0 },
                    None,
                );
                let light_back = self.rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F { r: 0.89, g: 0.91, b: 0.95, a: 1.0 },
                    None,
                );
                if let (Ok(db), Ok(lb)) = (dark_back, light_back) {
                    self.rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: stage_l, top: stage_t, right: mid_x, bottom: stage_b },
                            radiusX: 6.0,
                            radiusY: 6.0,
                        },
                        &db,
                    );
                    self.rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: mid_x, top: stage_t, right: stage_r, bottom: stage_b },
                            radiusX: 6.0,
                            radiusY: 6.0,
                        },
                        &lb,
                    );
                }

                let preview = compute_appearance_preview(
                    &self.settings,
                    is_windows_light_theme(),
                    get_windows_accent_rgb(),
                    is_windows_transparency_enabled(),
                );
                let pw = preview.pill_width_dip;
                let ph = preview.pill_height_dip;
                let px = (stage_l + stage_r - pw) / 2.0;
                let py = (stage_t + stage_b - ph) / 2.0;
                let pr = ph / 2.0;
                let op = preview.opacity_alpha;

                let pill_bg = self.rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: preview.palette.bg.r,
                        g: preview.palette.bg.g,
                        b: preview.palette.bg.b,
                        a: preview.palette.bg.a * op,
                    },
                    None,
                );
                let pill_border = self.rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: preview.palette.border.r,
                        g: preview.palette.border.g,
                        b: preview.palette.border.b,
                        a: preview.palette.border.a * op,
                    },
                    None,
                );
                let pill_accent = self.rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: preview.palette.accent.r,
                        g: preview.palette.accent.g,
                        b: preview.palette.accent.b,
                        a: preview.palette.accent.a * op,
                    },
                    None,
                );
                let pill_text = self.rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: preview.palette.text_primary.r,
                        g: preview.palette.text_primary.g,
                        b: preview.palette.text_primary.b,
                        a: preview.palette.text_primary.a * op,
                    },
                    None,
                );
                if let (Ok(bg_b), Ok(bd_b), Ok(ac_b), Ok(tx_b)) =
                    (pill_bg, pill_border, pill_accent, pill_text)
                {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: px, top: py, right: px + pw, bottom: py + ph },
                        radiusX: pr,
                        radiusY: pr,
                    };
                    self.rt.FillRoundedRectangle(&rr, &bg_b);
                    self.rt.DrawRoundedRectangle(&rr, &bd_b, 1.1, None);

                    let dot_w = 12.0 * preview.scale;
                    let dot_h = 6.0 * preview.scale;
                    let dot_x = px + 12.0 * preview.scale;
                    let dot_y = py + (ph - dot_h) / 2.0;
                    self.rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: dot_x,
                                top: dot_y,
                                right: dot_x + dot_w,
                                bottom: dot_y + dot_h,
                            },
                            radiusX: dot_h / 2.0,
                            radiusY: dot_h / 2.0,
                        },
                        &ac_b,
                    );

                    let sample_txt: Vec<u16> = "Helper Pill".encode_utf16().collect();
                    self.rt.DrawText(
                        &sample_txt,
                        &self.title_fmt,
                        &D2D_RECT_F {
                            left: dot_x + dot_w + 8.0 * preview.scale,
                            top: py,
                            right: px + pw - 10.0 * preview.scale,
                            bottom: py + ph,
                        },
                        &tx_b,
                        Default::default(),
                        Default::default(),
                    );
                }
            }

            let _ = self.rt.EndDraw(None, None);
        }
    }
}

pub fn open_or_focus_settings(
    pill_hwnd: HWND,
    settings: Settings,
    existing: Option<HWND>,
    icon: HICON,
) -> Option<HWND> {
    unsafe {
        if let Some(hwnd) = existing {
            if IsWindow(Some(hwnd)).as_bool() {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
                return Some(hwnd);
            }
        }

        let Ok(hinst) = GetModuleHandleW(None) else {
            return None;
        };
        let class_name = w!("HelperPillSettingsWindowClass");
        CLASS_REGISTERED.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinst.into(),
                hIcon: icon,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassExW(&wc);
        });

        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mon_rect = if GetMonitorInfoW(hmon, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        };

        let w_px = dip_to_px(720.0, 96);
        let h_px = dip_to_px(548.0, 96);
        let x = mon_rect.left + ((mon_rect.right - mon_rect.left) - w_px) / 2;
        let y = mon_rect.top + ((mon_rect.bottom - mon_rect.top) - h_px) / 2;

        let Ok(hwnd) = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Helper Pill — Settings"),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            w_px,
            h_px,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return None;
        };

        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );

        let dpi = GetDpiForWindow(hwnd).max(96);
        let scaled_w = dip_to_px(720.0, dpi);
        let scaled_h = dip_to_px(548.0, dpi);
        let sx = mon_rect.left + ((mon_rect.right - mon_rect.left) - scaled_w) / 2;
        let sy = mon_rect.top + ((mon_rect.bottom - mon_rect.top) - scaled_h) / 2;
        let _ = SetWindowPos(hwnd, None, sx, sy, scaled_w, scaled_h, SWP_NOZORDER);

        let Ok(state) = SettingsWinState::new(hwnd, pill_hwnd, dpi, settings) else {
            let _ = DestroyWindow(hwnd);
            return None;
        };
        let ptr = Box::into_raw(Box::new(state));
        SetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA, ptr as isize);

        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        (*ptr).draw();
        Some(hwnd)
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let ptr = GetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
        ) as *mut SettingsWinState;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let st = &mut *ptr;

        match msg {
            WM_ERASEBKGND => LRESULT(1),

            WM_PAINT => {
                st.draw();
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }

            WM_SIZE => {
                let w = (lparam.0 & 0xFFFF) as u32;
                let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
                if w > 0 && h > 0 {
                    let _ = st.rt.Resize(&D2D_SIZE_U {
                        width: w,
                        height: h,
                    });
                    st.draw();
                }
                LRESULT(0)
            }

            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                if new_dpi > 0 {
                    st.dpi = new_dpi;
                    st.rt.SetDpi(new_dpi as f32, new_dpi as f32);
                    let suggested = &*(lparam.0 as *const RECT);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        SWP_NOZORDER,
                    );
                    st.draw();
                }
                LRESULT(0)
            }

            WM_LBUTTONDOWN => {
                let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
                let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let scale = 96.0 / st.dpi.max(96) as f32;
                let (w_dip, _) = st.client_dip_size();
                if let Some(hit) = hit_test_settings(
                    x_px * scale,
                    y_px * scale,
                    w_dip,
                    st.category,
                    &st.settings,
                ) {
                    match hit {
                        SettingsHit::SelectCategory(cat) => {
                            st.category = cat;
                            st.focus = FocusTarget::Sidebar(cat);
                            st.draw();
                        }
                        SettingsHit::ToggleCard(idx) => {
                            st.focus = FocusTarget::Card(idx);
                            if step_card_value(&mut st.settings, st.category, idx, 1) {
                                let sync_autorun = st.category == SettingsCategory::General && idx == 0;
                                st.notify_pill(sync_autorun);
                            }
                            st.draw();
                        }
                        SettingsHit::SelectSegment(idx, seg) => {
                            st.focus = FocusTarget::Card(idx);
                            if apply_segment_selection(&mut st.settings, st.category, idx, seg) {
                                st.notify_pill(false);
                            }
                            st.draw();
                        }
                    }
                }
                LRESULT(0)
            }

            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                if vk == VK_ESCAPE.0 {
                    let _ = DestroyWindow(hwnd);
                    return LRESULT(0);
                }
                if vk == VK_TAB.0 {
                    let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                    st.focus = next_focus(st.focus, st.category, !shift);
                    if let FocusTarget::Sidebar(cat) = st.focus {
                        st.category = cat;
                    }
                    st.draw();
                    return LRESULT(0);
                }
                match st.focus {
                    FocusTarget::Sidebar(cat) => {
                        let idx = SettingsCategory::ALL
                            .iter()
                            .position(|&c| c == cat)
                            .unwrap_or(0);
                        if vk == VK_DOWN.0 {
                            let next = SettingsCategory::ALL[(idx + 1) % 3];
                            st.category = next;
                            st.focus = FocusTarget::Sidebar(next);
                            st.draw();
                        } else if vk == VK_UP.0 {
                            let prev = SettingsCategory::ALL[(idx + 2) % 3];
                            st.category = prev;
                            st.focus = FocusTarget::Sidebar(prev);
                            st.draw();
                        } else if vk == VK_RIGHT.0 || vk == VK_RETURN.0 || vk == VK_SPACE.0 {
                            st.focus = FocusTarget::Card(0);
                            st.draw();
                        }
                    }
                    FocusTarget::Card(idx) => {
                        let count = st.category.card_count();
                        if vk == VK_DOWN.0 {
                            st.focus = FocusTarget::Card((idx + 1) % count);
                            st.draw();
                        } else if vk == VK_UP.0 {
                            st.focus = FocusTarget::Card((idx + count - 1) % count);
                            st.draw();
                        } else if vk == VK_LEFT.0 {
                            if step_card_value(&mut st.settings, st.category, idx, -1) {
                                let sync_autorun = st.category == SettingsCategory::General && idx == 0;
                                st.notify_pill(sync_autorun);
                                st.draw();
                            }
                        } else if vk == VK_RIGHT.0 || vk == VK_SPACE.0 || vk == VK_RETURN.0 {
                            if step_card_value(&mut st.settings, st.category, idx, 1) {
                                let sync_autorun = st.category == SettingsCategory::General && idx == 0;
                                st.notify_pill(sync_autorun);
                                st.draw();
                            }
                        }
                    }
                }
                LRESULT(0)
            }

            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }

            WM_DESTROY => {
                let _ = PostMessageW(
                    Some(st.pill_hwnd),
                    WM_APP_SETTINGS_CLOSED,
                    WPARAM(0),
                    LPARAM(0),
                );
                SetWindowLongPtrW(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                    0,
                );
                drop(Box::from_raw(ptr));
                LRESULT(0)
            }

            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
