use std::ffi::c_void;
use std::mem::size_of;

use windows::core::{w, Interface, Result};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionGraphicsDevice, Compositor, SpriteVisual,
};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, RoInitialize,
    DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, RO_INIT_SINGLETHREADED,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NOTIFYICONDATAW, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible, LoadCursorW, LoadIconW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage, CREATESTRUCTW,
    EVENT_SYSTEM_FOREGROUND, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, IDI_APPLICATION,
    MA_NOACTIVATE, MF_STRING, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WINEVENT_OUTOFCONTEXT,
    WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::pill_logic::{
    compute_pill_geometry, is_rect_covering_monitor, is_shell_desktop_class,
    should_hide_for_fullscreen, PillGeometry, Rect,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_FOREGROUND_CHANGED: u32 = WM_APP + 2;
const FULLSCREEN_TIMER_ID: usize = 1;
const TRAY_ICON_ID: u32 = 1;
const IDM_QUIT: u32 = 1001;

struct PillApp {
    hwnd: HWND,
    dpi: u32,
    hovered: bool,
    tracking_leave: bool,
    hidden_for_fullscreen: bool,
    geom: PillGeometry,

    // Keep COM / WinRT objects alive for the lifetime of the window
    _dispatcher_queue: DispatcherQueueController,
    _compositor: Compositor,
    _target: DesktopWindowTarget,
    _graphics_device: CompositionGraphicsDevice,
    surface: CompositionDrawingSurface,
    visual: SpriteVisual,
    _d2d_factory: ID2D1Factory1,
    _d2d_device: ID2D1Device,
    _dwrite_factory: IDWriteFactory,
    title_format: IDWriteTextFormat,
    subtitle_format: IDWriteTextFormat,
    win_event_hook: HWINEVENTHOOK,
}

impl PillApp {
    unsafe fn new(hwnd: HWND, initial_dpi: u32, initial_geom: PillGeometry) -> Result<Self> { unsafe {
        let dispatcher_queue = CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?;

        let mut d3d_device = None;
        let hr = D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d_device),
            None,
            None,
        );
        if hr.is_err() {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                None,
            )?;
        }
        let d3d_device = d3d_device.expect("D3D11CreateDevice succeeded");
        let dxgi_device: IDXGIDevice = d3d_device.cast()?;

        let d2d_factory: ID2D1Factory1 =
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let d2d_device = d2d_factory.CreateDevice(&dxgi_device)?;

        let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let title_format = dwrite_factory.CreateTextFormat(
            w!("Segoe UI Variable Text"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            13.0,
            w!("en-us"),
        )?;
        title_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        title_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;

        let subtitle_format = dwrite_factory.CreateTextFormat(
            w!("Segoe UI Variable Text"),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            11.5,
            w!("en-us"),
        )?;
        subtitle_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        subtitle_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;

        let compositor = Compositor::new()?;
        let desktop_interop: ICompositorDesktopInterop = compositor.cast()?;
        let target = desktop_interop.CreateDesktopWindowTarget(hwnd, true)?;

        let compositor_interop: ICompositorInterop = compositor.cast()?;
        let graphics_device = compositor_interop.CreateGraphicsDevice(&d2d_device)?;

        let surface = graphics_device.CreateDrawingSurface(
            Size {
                Width: initial_geom.width_px as f32,
                Height: initial_geom.height_px as f32,
            },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;

        let brush = compositor.CreateSurfaceBrushWithSurface(&surface)?;
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetBrush(&brush)?;
        visual.SetSize(Vector2 {
            x: initial_geom.width_px as f32,
            y: initial_geom.height_px as f32,
        })?;
        target.SetRoot(&visual)?;

        let win_event_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        Ok(Self {
            hwnd,
            dpi: initial_dpi,
            hovered: false,
            tracking_leave: false,
            hidden_for_fullscreen: false,
            geom: initial_geom,
            _dispatcher_queue: dispatcher_queue,
            _compositor: compositor,
            _target: target,
            _graphics_device: graphics_device,
            surface,
            visual,
            _d2d_factory: d2d_factory,
            _d2d_device: d2d_device,
            _dwrite_factory: dwrite_factory,
            title_format,
            subtitle_format,
            win_event_hook,
        })
    }}

    unsafe fn draw(&self) -> Result<()> { unsafe {
        let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
        let mut offset = POINT::default();
        let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;

        dc.SetDpi(self.dpi as f32, self.dpi as f32);
        dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

        let dip_scale = 96.0 / self.dpi.max(96) as f32;
        dc.SetTransform(&Matrix3x2::translation(
            offset.x as f32 * dip_scale,
            offset.y as f32 * dip_scale,
        ));

        dc.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));

        let w = self.geom.width_dip;
        let h = self.geom.height_dip;
        let r = self.geom.corner_radius_dip;

        let pill_rect = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 0.5,
                top: 0.5,
                right: w - 0.5,
                bottom: h - 0.5,
            },
            radiusX: r,
            radiusY: r,
        };

        let bg_color = if self.hovered {
            D2D1_COLOR_F {
                r: 0.12,
                g: 0.13,
                b: 0.16,
                a: 0.96,
            }
        } else {
            D2D1_COLOR_F {
                r: 0.10,
                g: 0.11,
                b: 0.14,
                a: 0.92,
            }
        };
        let bg_brush = dc.CreateSolidColorBrush(&bg_color, None)?;
        dc.FillRoundedRectangle(&pill_rect, &bg_brush);

        let border_brush = dc.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: if self.hovered { 0.22 } else { 0.14 },
            },
            None,
        )?;
        dc.DrawRoundedRectangle(&pill_rect, &border_brush, 1.0, None);

        // Status indicator dot
        let dot_brush = dc.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 0.20,
                g: 0.83,
                b: 0.60,
                a: 1.0,
            },
            None,
        )?;
        let dot_center_y = if self.hovered { 24.0 } else { h / 2.0 };
        dc.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 {
                    x: 18.0,
                    y: dot_center_y,
                },
                radiusX: 4.0,
                radiusY: 4.0,
            },
            &dot_brush,
        );

        // Title text
        let text_brush = dc.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 0.95,
                g: 0.96,
                b: 0.98,
                a: 1.0,
            },
            None,
        )?;
        let title: Vec<u16> = "Helper Pill".encode_utf16().collect();
        let title_rect = if self.hovered {
            D2D_RECT_F {
                left: 30.0,
                top: 10.0,
                right: w - 16.0,
                bottom: 38.0,
            }
        } else {
            D2D_RECT_F {
                left: 30.0,
                top: 0.0,
                right: w - 14.0,
                bottom: h,
            }
        };
        dc.DrawText(
            &title,
            &self.title_format,
            &title_rect,
            &text_brush,
            Default::default(),
            Default::default(),
        );

        if self.hovered {
            let sub_brush = dc.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 0.64,
                    g: 0.68,
                    b: 0.74,
                    a: 1.0,
                },
                None,
            )?;
            let sub: Vec<u16> = "Ready • Right-click tray icon to quit"
                .encode_utf16()
                .collect();
            let sub_rect = D2D_RECT_F {
                left: 30.0,
                top: 36.0,
                right: w - 16.0,
                bottom: h - 12.0,
            };
            dc.DrawText(
                &sub,
                &self.subtitle_format,
                &sub_rect,
                &sub_brush,
                Default::default(),
                Default::default(),
            );
        }

        dc.SetTransform(&Matrix3x2::identity());
        interop.EndDraw()?;
        Ok(())
    }}

    unsafe fn update_layout_and_redraw(&mut self) -> Result<()> { unsafe {
        let monitor = primary_monitor_rect();
        self.geom = compute_pill_geometry(monitor, self.dpi, self.hovered);

        SetWindowPos(
            self.hwnd,
            Some(HWND_TOPMOST),
            self.geom.x,
            self.geom.y,
            self.geom.width_px,
            self.geom.height_px,
            SWP_NOACTIVATE,
        )?;

        let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
        interop.Resize(SIZE {
            cx: self.geom.width_px,
            cy: self.geom.height_px,
        })?;
        self.visual.SetSize(Vector2 {
            x: self.geom.width_px as f32,
            y: self.geom.height_px as f32,
        })?;

        self.draw()
    }}

    unsafe fn check_fullscreen(&mut self) { unsafe {
        let quns_fullscreen = match SHQueryUserNotificationState() {
            Ok(state) => {
                state == QUNS_BUSY
                    || state == QUNS_RUNNING_D3D_FULL_SCREEN
                    || state == QUNS_PRESENTATION_MODE
            }
            Err(_) => false,
        };

        let fg_covers = is_foreground_window_fullscreen(self.hwnd);
        let should_hide = should_hide_for_fullscreen(quns_fullscreen, fg_covers);

        if should_hide != self.hidden_for_fullscreen {
            self.hidden_for_fullscreen = should_hide;
            if should_hide {
                if self.hovered {
                    self.hovered = false;
                    self.tracking_leave = false;
                    let _ = self.update_layout_and_redraw();
                }
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }}
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RoInitialize(RO_INIT_SINGLETHREADED)?;

        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("HelperPillWindowClass");

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let monitor = primary_monitor_rect();
        // Initial geometry at 96 DPI, then immediately refined once HWND exists.
        let initial_geom = compute_pill_geometry(monitor, 96, false);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            class_name,
            w!("Helper Pill"),
            WS_POPUP,
            initial_geom.x,
            initial_geom.y,
            initial_geom.width_px,
            initial_geom.height_px,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?;

        let dpi = GetDpiForWindow(hwnd);
        let geom = compute_pill_geometry(monitor, dpi, false);
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            geom.x,
            geom.y,
            geom.width_px,
            geom.height_px,
            SWP_NOACTIVATE,
        )?;

        let app = Box::new(PillApp::new(hwnd, dpi, geom)?);
        app.draw()?;

        let app_ptr = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);

        // Store HWND globally for WinEventHook callback
        HOOK_HWND.store(hwnd.0 as usize, std::sync::atomic::Ordering::Relaxed);

        add_tray_icon(hwnd)?;
        SetTimer(Some(hwnd), FULLSCREEN_TIMER_ID, 1000, None);

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        Ok(())
    }
}

static HOOK_HWND: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe extern "system" fn win_event_proc(
    _h_win_event_hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) { unsafe {
    let raw = HOOK_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if raw != 0 {
        let _ = PostMessageW(
            Some(HWND(raw as *mut c_void)),
            WM_APP_FOREGROUND_CHANGED,
            WPARAM(0),
            LPARAM(0),
        );
    }
}}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT { unsafe {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillApp;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),

        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN
        | WM_MBUTTONUP => LRESULT(0),

        WM_MOUSEMOVE => {
            if !app.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                app.tracking_leave = true;
            }
            if !app.hovered {
                app.hovered = true;
                let _ = app.update_layout_and_redraw();
            }
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            app.tracking_leave = false;
            if app.hovered {
                app.hovered = false;
                let _ = app.update_layout_and_redraw();
            }
            LRESULT(0)
        }

        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            if new_dpi > 0 && new_dpi != app.dpi {
                app.dpi = new_dpi;
                let _ = app.update_layout_and_redraw();
            }
            LRESULT(0)
        }

        WM_TIMER => {
            if wparam.0 == FULLSCREEN_TIMER_ID {
                app.check_fullscreen();
            }
            LRESULT(0)
        }

        WM_APP_FOREGROUND_CHANGED => {
            app.check_fullscreen();
            LRESULT(0)
        }

        WM_APP_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU || event == WM_LBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }

        WM_DESTROY => {
            HOOK_HWND.store(0, std::sync::atomic::Ordering::Relaxed);
            if !app.win_event_hook.is_invalid() {
                let _ = UnhookWinEvent(app.win_event_hook);
            }
            remove_tray_icon(hwnd);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            PostQuitMessage(0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}}

unsafe fn primary_monitor_rect() -> Rect { unsafe {
    let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(hmon, &mut info).as_bool() {
        Rect {
            left: info.rcMonitor.left,
            top: info.rcMonitor.top,
            right: info.rcMonitor.right,
            bottom: info.rcMonitor.bottom,
        }
    } else {
        Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    }
}}

unsafe fn is_foreground_window_fullscreen(pill_hwnd: HWND) -> bool { unsafe {
    let fg = GetForegroundWindow();
    if fg.0.is_null() || fg == pill_hwnd {
        return false;
    }
    if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
        return false;
    }

    let mut cloaked: u32 = 0;
    if DwmGetWindowAttribute(
        fg,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut c_void,
        size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
    {
        return false;
    }

    let mut class_buf = [0u16; 128];
    let len = GetClassNameW(fg, &mut class_buf);
    if len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
        if is_shell_desktop_class(&class_name) {
            return false;
        }
    }

    let mut fg_rect = RECT::default();
    if GetWindowRect(fg, &mut fg_rect).is_err() {
        return false;
    }

    let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    let mut mon_info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(hmon, &mut mon_info).as_bool() {
        return false;
    }

    let w_rect = Rect {
        left: fg_rect.left,
        top: fg_rect.top,
        right: fg_rect.right,
        bottom: fg_rect.bottom,
    };
    let m_rect = Rect {
        left: mon_info.rcMonitor.left,
        top: mon_info.rcMonitor.top,
        right: mon_info.rcMonitor.right,
        bottom: mon_info.rcMonitor.bottom,
    };

    is_rect_covering_monitor(w_rect, m_rect)
}}

unsafe fn add_tray_icon(hwnd: HWND) -> Result<()> { unsafe {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: LoadIconW(None, IDI_APPLICATION)?,
        ..Default::default()
    };
    let tip: Vec<u16> = "Helper Pill".encode_utf16().collect();
    let count = tip.len().min(nid.szTip.len() - 1);
    nid.szTip[..count].copy_from_slice(&tip[..count]);
    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    Ok(())
}}

unsafe fn remove_tray_icon(hwnd: HWND) { unsafe {
    let nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}}

unsafe fn show_tray_menu(hwnd: HWND) { unsafe {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let _ = AppendMenuW(menu, MF_STRING, IDM_QUIT as usize, w!("Quit Helper Pill"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);

    let cmd = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
        pt.x,
        pt.y,
        Some(0),
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);

    if cmd.0 as u32 == IDM_QUIT {
        let _ = DestroyWindow(hwnd);
    }
}}
