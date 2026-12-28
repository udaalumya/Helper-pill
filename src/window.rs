use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::SystemTime;

use notify::RecommendedWatcher;
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionGraphicsDevice, CompositionRoundedRectangleGeometry,
    Compositor, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1LinearGradientBrush, ID2D1RenderTarget, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAKED, DWMWA_USE_HOSTBACKDROPBRUSH,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, PtInRect, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, RoInitialize, DQTAT_COM_STA,
    DQTYPE_THREAD_CURRENT, RO_INIT_SINGLETHREADED,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NOTIFYICONDATAW, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible, IsZoomed,
    KillTimer, LoadCursorW, LoadIconW, LoadImageW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu,
    TranslateMessage, CREATESTRUCTW, EVENT_SYSTEM_FOREGROUND, GWLP_USERDATA, GWL_STYLE, HICON,
    HWND_TOPMOST, IDC_ARROW, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, MA_NOACTIVATE,
    MF_SEPARATOR, MF_STRING, MSG, SM_CXDRAG, SM_CXSMICON, SM_CYDRAG, SM_CYSMICON, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RETURNCMD, WINEVENT_OUTOFCONTEXT, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_DPICHANGED,
    WM_DWMCOLORIZATIONCOLORCHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::eject_check::{has_resolved_file_or_folder, EjectCheckResult, RemovableDrive};
use crate::pill_logic::{
    compute_pill_geometry_for_tab, compute_pill_geometry_with_popup, format_closed_pill_label,
    hit_test_eject, hit_test_popup_action, hit_test_recent_file_row, hit_test_slow_pc,
    hit_test_tab_bar, hit_test_tidy_action, hit_test_tidy_row, is_rect_covering_monitor,
    is_shell_desktop_class, resolve_closed_pill_news, resolve_collapsed_mode,
    resolve_palette_glass, should_hide_for_fullscreen, should_show_popup, ClosedPillNews,
    CollapsedMode, EjectHit, PillGeometry, PillPalette, PillTab, PopupEvent, Rect, Rgba,
    SlowPcHit, TidyAction, AMBER_ACCENT_RGB, EJECT_BLOCKER_ROW_HEIGHT_DIP,
    EJECT_DRIVE_ROW_HEIGHT_DIP, eject_layout, MAX_RECENT_FILES, MAX_TIDY_VISIBLE,
    RECENT_LIST_TOP_DIP, RECENT_ROW_HEIGHT_DIP, SLOW_CPU_TOP_DIP, SLOW_MEM_TOP_DIP,
    SLOW_ROW_HEIGHT_DIP,
};
use crate::recent_files::{
    detect_new_download, format_relative_age, format_size, scan_download_paths, scan_recent_files,
    FolderSource, RecentFile,
};
use crate::settings::{
    load_settings, AccentMode, OpenMode, Settings, ThemeMode,
};
use crate::settings_window::{
    open_or_focus_settings, WM_APP_SETTINGS_CLOSED, WM_APP_SETTINGS_RELOAD,
};
use crate::shell_ops::{
    check_and_try_eject, close_app_gracefully, discover_known_folders, drag_drop_file,
    extract_icon_bgra, get_windows_accent_rgb, is_start_with_windows_enabled,
    is_windows_light_theme, is_windows_transparency_enabled, list_removable_drives, open_file,
    run_elevated_eject_helper, start_folder_watcher, DecodedIcon,
};
use crate::slow_pc::{sample_slow_pc, AppUsage, SlowPcReport};
use crate::tidy_up::{
    move_to_review, scan_downloads_tidy_up, undo_move_batch, MoveBatch, TidyCandidate, TidyReason,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DEVICECHANGE: u32 = 0x0219;
const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_FOREGROUND_CHANGED: u32 = WM_APP + 2;
const WM_APP_FILES_CHANGED: u32 = WM_APP + 3;
const WM_APP_SLOW_PC_READY: u32 = WM_APP + 4;
const WM_APP_EJECT_READY: u32 = WM_APP + 5;
const WM_APP_ICONS_READY: u32 = WM_APP + 6;
const WM_APP_OPEN_SETTINGS: u32 = WM_APP + 7;
const FULLSCREEN_TIMER_ID: usize = 1;
const FILES_DEBOUNCE_TIMER_ID: usize = 2;
const OPEN_DELAY_TIMER_ID: usize = 3;
const CLOSE_DELAY_TIMER_ID: usize = 4;
const NEWS_CLEAR_TIMER_ID: usize = 5;
const POPUP_TIMER_ID: usize = 6;
const TRAY_ICON_ID: u32 = 1;
const IDM_QUIT: u32 = 1001;
const IDM_SETTINGS: u32 = 1002;

fn to_d2d_color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

struct PendingClose {
    app_name: String,
    pids: Vec<u32>,
}

struct PillApp {
    hwnd: HWND,
    settings_hwnd: Option<HWND>,
    dpi: u32,
    settings: Settings,
    hovered: bool,
    open_timer_active: bool,
    close_timer_active: bool,
    active_tab: PillTab,
    hovered_row: Option<usize>,
    drag_candidate: Option<(usize, i32, i32)>,
    tracking_leave: bool,
    hidden_for_fullscreen: bool,
    minimized_for_max: bool,
    hovering_thin_line: bool,
    news_safe_unplug: Option<char>,
    news_new_download: Option<String>,
    active_popup: Option<PopupEvent>,
    geom: PillGeometry,
    known_folders: Vec<(FolderSource, PathBuf)>,
    recent_files: Vec<RecentFile>,
    seen_download_paths: HashSet<PathBuf>,
    tidy_items: Vec<TidyCandidate>,
    tidy_scanned: bool,
    last_move_batch: Option<MoveBatch>,
    tidy_status: Option<String>,
    slow_report: Option<SlowPcReport>,
    slow_loading: bool,
    slow_rx: Option<Receiver<SlowPcReport>>,
    eject_drives: Vec<RemovableDrive>,
    eject_active_letter: Option<char>,
    eject_admin_checked: bool,
    eject_result: Option<EjectCheckResult>,
    eject_loading: bool,
    eject_rx: Option<Receiver<EjectCheckResult>>,
    pending_close: Option<PendingClose>,
    icon_cache: RefCell<HashMap<String, Option<DecodedIcon>>>,
    icon_bitmaps: RefCell<HashMap<String, ID2D1Bitmap>>,
    icon_req_tx: Sender<(String, PathBuf)>,
    icon_res_rx: Receiver<(String, Option<DecodedIcon>)>,
    _watcher: Option<RecommendedWatcher>,

    // Keep COM / WinRT objects alive for the lifetime of the window
    _dispatcher_queue: DispatcherQueueController,
    _compositor: Compositor,
    _target: DesktopWindowTarget,
    root_visual: ContainerVisual,
    backdrop_visual: Option<SpriteVisual>,
    backdrop_geom: Option<CompositionRoundedRectangleGeometry>,
    _graphics_device: CompositionGraphicsDevice,
    surface: CompositionDrawingSurface,
    visual: SpriteVisual,
    _d2d_factory: ID2D1Factory1,
    _d2d_device: ID2D1Device,
    _dwrite_factory: IDWriteFactory,
    title_format: IDWriteTextFormat,
    center_format: IDWriteTextFormat,
    row_name_format: IDWriteTextFormat,
    subtitle_format: IDWriteTextFormat,
    wrap_format: IDWriteTextFormat,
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

        let center_format = dwrite_factory.CreateTextFormat(
            w!("Segoe UI Variable Text"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            11.5,
            w!("en-us"),
        )?;
        center_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        center_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        center_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;

        let row_name_format = dwrite_factory.CreateTextFormat(
            w!("Segoe UI Variable Text"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.5,
            w!("en-us"),
        )?;
        row_name_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        row_name_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        row_name_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        if let Ok(ellipsis) = dwrite_factory.CreateEllipsisTrimmingSign(&row_name_format) {
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            let _ = row_name_format.SetTrimming(&trimming, Some(&ellipsis));
        }

        let subtitle_format = dwrite_factory.CreateTextFormat(
            w!("Segoe UI Variable Text"),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            11.0,
            w!("en-us"),
        )?;
        subtitle_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        subtitle_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        subtitle_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;

        let wrap_format = dwrite_factory.CreateTextFormat(
            w!("Segoe UI Variable Text"),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            11.5,
            w!("en-us"),
        )?;
        wrap_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        wrap_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
        wrap_format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;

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

        let root_visual = compositor.CreateContainerVisual()?;
        let mut backdrop_visual = None;
        let mut backdrop_geom = None;
        if let Ok(backdrop_brush) = compositor.CreateHostBackdropBrush() {
            if let (Ok(bv), Ok(geom)) = (
                compositor.CreateSpriteVisual(),
                compositor.CreateRoundedRectangleGeometry(),
            ) {
                let _ = geom.SetSize(Vector2 {
                    x: initial_geom.width_px as f32,
                    y: initial_geom.height_px as f32,
                });
                let _ = geom.SetCornerRadius(Vector2 {
                    x: initial_geom.corner_radius_dip,
                    y: initial_geom.corner_radius_dip,
                });
                if let Ok(clip) = compositor.CreateGeometricClipWithGeometry(&geom) {
                    let _ = bv.SetClip(&clip);
                }
                let _ = bv.SetBrush(&backdrop_brush);
                let _ = bv.SetSize(Vector2 {
                    x: initial_geom.width_px as f32,
                    y: initial_geom.height_px as f32,
                });
                let _ = root_visual.Children()?.InsertAtTop(&bv);
                backdrop_visual = Some(bv);
                backdrop_geom = Some(geom);
            }
        }
        root_visual.Children()?.InsertAtTop(&visual)?;
        target.SetRoot(&root_visual)?;

        let win_event_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        let known_folders = discover_known_folders();
        let recent_files = scan_recent_files(&known_folders, MAX_RECENT_FILES);
        let seen_download_paths = known_folders
            .iter()
            .find(|(src, _)| *src == FolderSource::Downloads)
            .map(|(_, dir)| scan_download_paths(dir))
            .unwrap_or_default();
        let watcher = start_folder_watcher(&known_folders, hwnd, WM_APP_FILES_CHANGED);

        let mut settings = load_settings();
        settings.start_with_windows = is_start_with_windows_enabled();
        let _ = root_visual.SetOpacity(settings.opacity.alpha());

        let (icon_req_tx, icon_req_rx) = std::sync::mpsc::channel::<(String, PathBuf)>();
        let (icon_res_tx, icon_res_rx) = std::sync::mpsc::channel::<(String, Option<DecodedIcon>)>();
        let icon_hwnd_raw = hwnd.0 as usize;
        std::thread::spawn(move || {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            while let Ok((key, path)) = icon_req_rx.recv() {
                let icon = extract_icon_bgra(&path);
                let _ = icon_res_tx.send((key, icon));
                while let Ok((next_key, next_path)) = icon_req_rx.try_recv() {
                    let next_icon = extract_icon_bgra(&next_path);
                    let _ = icon_res_tx.send((next_key, next_icon));
                }
                let _ = PostMessageW(
                    Some(HWND(icon_hwnd_raw as *mut c_void)),
                    WM_APP_ICONS_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            windows::Win32::System::Com::CoUninitialize();
        });

        Ok(Self {
            hwnd,
            settings_hwnd: None,
            dpi: initial_dpi,
            settings,
            hovered: false,
            open_timer_active: false,
            close_timer_active: false,
            active_tab: PillTab::Recent,
            hovered_row: None,
            drag_candidate: None,
            tracking_leave: false,
            hidden_for_fullscreen: false,
            minimized_for_max: false,
            hovering_thin_line: false,
            news_safe_unplug: None,
            news_new_download: None,
            active_popup: None,
            geom: initial_geom,
            known_folders,
            recent_files,
            seen_download_paths,
            tidy_items: Vec::new(),
            tidy_scanned: false,
            last_move_batch: None,
            tidy_status: None,
            slow_report: None,
            slow_loading: false,
            slow_rx: None,
            eject_drives: Vec::new(),
            eject_active_letter: None,
            eject_admin_checked: false,
            eject_result: None,
            eject_loading: false,
            eject_rx: None,
            pending_close: None,
            icon_cache: RefCell::new(HashMap::new()),
            icon_bitmaps: RefCell::new(HashMap::new()),
            icon_req_tx,
            icon_res_rx,
            _watcher: watcher,
            _dispatcher_queue: dispatcher_queue,
            _compositor: compositor,
            _target: target,
            root_visual,
            backdrop_visual,
            backdrop_geom,
            _graphics_device: graphics_device,
            surface,
            visual,
            _d2d_factory: d2d_factory,
            _d2d_device: d2d_device,
            _dwrite_factory: dwrite_factory,
            title_format,
            center_format,
            row_name_format,
            subtitle_format,
            wrap_format,
            win_event_hook,
        })
    }}

    fn current_closed_news(&self) -> Option<ClosedPillNews> {
        let tidy_free_bytes = if self.tidy_scanned {
            self.tidy_items.iter().map(|i| i.size_bytes).sum()
        } else {
            0
        };
        resolve_closed_pill_news(
            self.news_safe_unplug,
            self.news_new_download.as_deref(),
            tidy_free_bytes,
        )
    }

    fn is_glass_active(&self) -> bool {
        self.backdrop_visual.is_some() && is_windows_transparency_enabled()
    }

    fn current_palette(&self) -> PillPalette {
        let is_light = match self.settings.theme {
            ThemeMode::Dark => false,
            ThemeMode::Light => true,
            ThemeMode::FollowWindows => is_windows_light_theme(),
        };
        let accent_rgb = match self.settings.accent {
            AccentMode::Amber => AMBER_ACCENT_RGB,
            AccentMode::WindowsAccent => get_windows_accent_rgb().unwrap_or(AMBER_ACCENT_RGB),
        };
        resolve_palette_glass(is_light, accent_rgb, self.is_glass_active())
    }

    unsafe fn draw(&self) -> Result<()> { unsafe {
        let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
        let mut offset = POINT::default();
        let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;

        let eff_dpi = self.dpi.max(96) as f32 * self.settings.size.scale();
        dc.SetDpi(eff_dpi, eff_dpi);
        dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

        let dip_scale = 96.0 / eff_dpi;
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

        let pal = self.current_palette();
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

        let bg_color = to_d2d_color(if self.hovered { pal.bg_hover } else { pal.bg });
        let bg_brush = dc.CreateSolidColorBrush(&bg_color, None)?;
        dc.FillRoundedRectangle(&pill_rect, &bg_brush);

        // Top-lit thin bright rim (brighter on top, softer on bottom)
        let is_light = match self.settings.theme {
            ThemeMode::Dark => false,
            ThemeMode::Light => true,
            ThemeMode::FollowWindows => is_windows_light_theme(),
        };
        let rim_stops = if is_light {
            [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.80 },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.14 },
                },
            ]
        } else {
            [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.58 },
                },
                D2D1_GRADIENT_STOP {
                    position: 0.45,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.20 },
                },
            ]
        };
        if let Ok(stop_col) = ID2D1RenderTarget::CreateGradientStopCollection(
            &dc,
            &rim_stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        ) {
            if let Ok(rim_brush) = dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { x: 0.0, y: 0.0 },
                    endPoint: Vector2 { x: 0.0, y: h },
                },
                None,
                &stop_col,
            ) {
                let rim: ID2D1LinearGradientBrush = rim_brush;
                dc.DrawRoundedRectangle(&pill_rect, &rim, 1.1, None);
            }
        } else {
            let border_brush = dc.CreateSolidColorBrush(&to_d2d_color(pal.border), None)?;
            dc.DrawRoundedRectangle(&pill_rect, &border_brush, 1.0, None);
        }

        let is_thin_line = !self.hovered
            && self.active_popup.is_none()
            && resolve_collapsed_mode(self.minimized_for_max, self.hovering_thin_line)
                == CollapsedMode::ThinLine;

        let dot_brush = dc.CreateSolidColorBrush(&to_d2d_color(pal.accent), None)?;
        if !is_thin_line && (self.hovered || self.active_popup.is_none()) {
            let dot_center_y = if self.hovered { 19.0 } else { h / 2.0 };
            dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: 12.0,
                        top: dot_center_y - 3.0,
                        right: 24.0,
                        bottom: dot_center_y + 3.0,
                    },
                    radiusX: 3.0,
                    radiusY: 3.0,
                },
                &dot_brush,
            );
        }

        let text_brush = dc.CreateSolidColorBrush(&to_d2d_color(pal.text_primary), None)?;
        let sub_brush = dc.CreateSolidColorBrush(&to_d2d_color(pal.text_secondary), None)?;
        let divider_brush = dc.CreateSolidColorBrush(&to_d2d_color(pal.divider), None)?;
        let tab_active_text =
            dc.CreateSolidColorBrush(&to_d2d_color(pal.tab_active_text), None)?;
        let accent_brush = dc.CreateSolidColorBrush(&to_d2d_color(pal.accent), None)?;
        let accent_text_brush =
            dc.CreateSolidColorBrush(&to_d2d_color(pal.accent_text), None)?;

        if is_thin_line {
            dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: w / 2.0 - 16.0,
                        top: h / 2.0 - 1.0,
                        right: w / 2.0 + 16.0,
                        bottom: h / 2.0 + 1.0,
                    },
                    radiusX: 1.0,
                    radiusY: 1.0,
                },
                &dot_brush,
            );
        } else if !self.hovered {
            if let Some(popup) = &self.active_popup {
                let fallback_bg = dc.CreateSolidColorBrush(&to_d2d_color(pal.btn_bg), None)?;
                let (icon_key, icon_path, title_txt, sub_txt, btn_txt) = match popup {
                    PopupEvent::DownloadFinished { name, path } => (
                        format!("file:{}", path.to_string_lossy().to_lowercase()),
                        Some(path.as_path()),
                        "New download",
                        name.as_str(),
                        "Open",
                    ),
                    PopupEvent::UsbDrivePlugged { letter, label } => (
                        format!("drive:{letter}"),
                        None,
                        "USB drive ready",
                        label.as_str(),
                        "Eject",
                    ),
                };
                self.draw_row_icon(
                    &dc,
                    &icon_key,
                    icon_path,
                    D2D_RECT_F {
                        left: 14.0,
                        top: 16.0,
                        right: 36.0,
                        bottom: 38.0,
                    },
                    &fallback_bg,
                    &accent_brush,
                );

                let t_u16: Vec<u16> = title_txt.encode_utf16().collect();
                dc.DrawText(
                    &t_u16,
                    &self.row_name_format,
                    &D2D_RECT_F {
                        left: 44.0,
                        top: 8.0,
                        right: 216.0,
                        bottom: 26.0,
                    },
                    &text_brush,
                    Default::default(),
                    Default::default(),
                );
                let s_u16: Vec<u16> = sub_txt.encode_utf16().collect();
                dc.DrawText(
                    &s_u16,
                    &self.subtitle_format,
                    &D2D_RECT_F {
                        left: 44.0,
                        top: 26.0,
                        right: 216.0,
                        bottom: 46.0,
                    },
                    &sub_brush,
                    Default::default(),
                    Default::default(),
                );

                let act_rect = D2D_RECT_F {
                    left: 224.0,
                    top: 12.0,
                    right: 288.0,
                    bottom: 42.0,
                };
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: act_rect,
                        radiusX: 14.0,
                        radiusY: 14.0,
                    },
                    &accent_brush,
                );
                let b_u16: Vec<u16> = btn_txt.encode_utf16().collect();
                dc.DrawText(
                    &b_u16,
                    &self.center_format,
                    &act_rect,
                    &accent_text_brush,
                    Default::default(),
                    Default::default(),
                );
            } else {
                let news = self.current_closed_news();
                let label = format_closed_pill_label(news.as_ref());
                let title: Vec<u16> = label.encode_utf16().collect();
                let title_rect = D2D_RECT_F {
                    left: 30.0,
                    top: 0.0,
                    right: w - 14.0,
                    bottom: h,
                };
                dc.DrawText(
                    &title,
                    &self.title_format,
                    &title_rect,
                    &text_brush,
                    Default::default(),
                    Default::default(),
                );
            }
        } else {
            // Segmented tab bar container
            let seg_track_brush = dc.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: pal.text_primary.r,
                    g: pal.text_primary.g,
                    b: pal.text_primary.b,
                    a: 0.06,
                },
                None,
            )?;
            dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: 28.0,
                        top: 5.5,
                        right: 324.0,
                        bottom: 32.5,
                    },
                    radiusX: 13.5,
                    radiusY: 13.5,
                },
                &seg_track_brush,
            );
            let tab_active_bg =
                dc.CreateSolidColorBrush(&to_d2d_color(pal.tab_active_bg), None)?;

            let recent_rect = D2D_RECT_F {
                left: 30.0,
                top: 7.0,
                right: 96.0,
                bottom: 31.0,
            };
            if self.active_tab == PillTab::Recent {
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: recent_rect,
                        radiusX: 12.0,
                        radiusY: 12.0,
                    },
                    &tab_active_bg,
                );
            }
            let recent_lbl: Vec<u16> = "Recent".encode_utf16().collect();
            dc.DrawText(
                &recent_lbl,
                &self.center_format,
                &recent_rect,
                if self.active_tab == PillTab::Recent {
                    &tab_active_text
                } else {
                    &sub_brush
                },
                Default::default(),
                Default::default(),
            );

            let tidy_rect = D2D_RECT_F {
                left: 100.0,
                top: 7.0,
                right: 172.0,
                bottom: 31.0,
            };
            if self.active_tab == PillTab::TidyUp {
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: tidy_rect,
                        radiusX: 12.0,
                        radiusY: 12.0,
                    },
                    &tab_active_bg,
                );
            }
            let tidy_lbl: Vec<u16> = "Tidy-up".encode_utf16().collect();
            dc.DrawText(
                &tidy_lbl,
                &self.center_format,
                &tidy_rect,
                if self.active_tab == PillTab::TidyUp {
                    &tab_active_text
                } else {
                    &sub_brush
                },
                Default::default(),
                Default::default(),
            );

            let slow_rect = D2D_RECT_F {
                left: 176.0,
                top: 7.0,
                right: 250.0,
                bottom: 31.0,
            };
            if self.active_tab == PillTab::SlowPc {
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: slow_rect,
                        radiusX: 12.0,
                        radiusY: 12.0,
                    },
                    &tab_active_bg,
                );
            }
            let slow_lbl: Vec<u16> = "Slow PC".encode_utf16().collect();
            dc.DrawText(
                &slow_lbl,
                &self.center_format,
                &slow_rect,
                if self.active_tab == PillTab::SlowPc {
                    &tab_active_text
                } else {
                    &sub_brush
                },
                Default::default(),
                Default::default(),
            );

            let eject_rect = D2D_RECT_F {
                left: 254.0,
                top: 7.0,
                right: 322.0,
                bottom: 31.0,
            };
            if self.active_tab == PillTab::Eject {
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: eject_rect,
                        radiusX: 12.0,
                        radiusY: 12.0,
                    },
                    &tab_active_bg,
                );
            }
            let eject_lbl: Vec<u16> = "Eject".encode_utf16().collect();
            dc.DrawText(
                &eject_lbl,
                &self.center_format,
                &eject_rect,
                if self.active_tab == PillTab::Eject {
                    &tab_active_text
                } else {
                    &sub_brush
                },
                Default::default(),
                Default::default(),
            );

            match self.active_tab {
                PillTab::Recent => {
                    if self.recent_files.is_empty() {
                        let empty: Vec<u16> =
                            "No recent files in Downloads, Desktop, or Screenshots"
                                .encode_utf16()
                                .collect();
                        let empty_rect = D2D_RECT_F {
                            left: 16.0,
                            top: RECENT_LIST_TOP_DIP,
                            right: w - 16.0,
                            bottom: h - 10.0,
                        };
                        dc.DrawText(
                            &empty,
                            &self.subtitle_format,
                            &empty_rect,
                            &sub_brush,
                            Default::default(),
                            Default::default(),
                        );
                    } else {
                        let fallback_bg = dc.CreateSolidColorBrush(&to_d2d_color(pal.btn_bg), None)?;
                        let hover_brush =
                            dc.CreateSolidColorBrush(&to_d2d_color(pal.row_hover_bg), None)?;
                        let now = SystemTime::now();

                        for (idx, item) in self.recent_files.iter().enumerate() {
                            let row_top =
                                RECENT_LIST_TOP_DIP + (idx as f32 * RECENT_ROW_HEIGHT_DIP);
                            let row_bottom = row_top + RECENT_ROW_HEIGHT_DIP;

                            if self.hovered_row == Some(idx) {
                                let row_bg = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: 10.0,
                                        top: row_top + 1.0,
                                        right: w - 10.0,
                                        bottom: row_bottom - 1.0,
                                    },
                                    radiusX: 10.0,
                                    radiusY: 10.0,
                                };
                                dc.FillRoundedRectangle(&row_bg, &hover_brush);
                            }

                            let icon_key = format!("file:{}", item.path.to_string_lossy().to_lowercase());
                            self.draw_row_icon(
                                &dc,
                                &icon_key,
                                Some(&item.path),
                                D2D_RECT_F {
                                    left: 16.0,
                                    top: row_top + 10.0,
                                    right: 36.0,
                                    bottom: row_top + 30.0,
                                },
                                &fallback_bg,
                                &accent_brush,
                            );

                            let name_u16: Vec<u16> = item.name.encode_utf16().collect();
                            let name_rect = D2D_RECT_F {
                                left: 44.0,
                                top: row_top + 4.0,
                                right: w - 16.0,
                                bottom: row_top + 22.0,
                            };
                            dc.DrawText(
                                &name_u16,
                                &self.row_name_format,
                                &name_rect,
                                &text_brush,
                                Default::default(),
                                Default::default(),
                            );

                            let meta = format!(
                                "{}  •  {}  •  {}",
                                item.source.label(),
                                format_size(item.size_bytes),
                                format_relative_age(now, item.modified)
                            );
                            let meta_u16: Vec<u16> = meta.encode_utf16().collect();
                            let meta_rect = D2D_RECT_F {
                                left: 44.0,
                                top: row_top + 21.0,
                                right: w - 16.0,
                                bottom: row_bottom - 3.0,
                            };
                            dc.DrawText(
                                &meta_u16,
                                &self.subtitle_format,
                                &meta_rect,
                                &sub_brush,
                                Default::default(),
                                Default::default(),
                            );

                            if idx + 1 < self.recent_files.len() {
                                dc.DrawLine(
                                    Vector2 { x: 16.0, y: row_bottom },
                                    Vector2 { x: w - 16.0, y: row_bottom },
                                    &divider_brush,
                                    1.0,
                                    None,
                                );
                            }
                        }
                    }
                }

                PillTab::TidyUp => {
                    let btn_bg = dc.CreateSolidColorBrush(&to_d2d_color(pal.btn_bg), None)?;
                    let btn_disabled =
                        dc.CreateSolidColorBrush(&to_d2d_color(pal.btn_disabled_bg), None)?;
                    let hover_brush =
                        dc.CreateSolidColorBrush(&to_d2d_color(pal.row_hover_bg), None)?;

                    if self.tidy_items.is_empty() {
                        let msg = self
                            .tidy_status
                            .as_deref()
                            .unwrap_or("Downloads looks tidy — no old installers or duplicates");
                        let msg_u16: Vec<u16> = msg.encode_utf16().collect();
                        let msg_rect = D2D_RECT_F {
                            left: 16.0,
                            top: RECENT_LIST_TOP_DIP,
                            right: w - 16.0,
                            bottom: RECENT_LIST_TOP_DIP + 42.0,
                        };
                        dc.DrawText(
                            &msg_u16,
                            &self.subtitle_format,
                            &msg_rect,
                            &sub_brush,
                            Default::default(),
                            Default::default(),
                        );
                    } else {
                        for (idx, item) in self.tidy_items.iter().take(MAX_TIDY_VISIBLE).enumerate() {
                            let row_top =
                                RECENT_LIST_TOP_DIP + (idx as f32 * RECENT_ROW_HEIGHT_DIP);
                            let row_bottom = row_top + RECENT_ROW_HEIGHT_DIP;

                            if self.hovered_row == Some(idx) {
                                let row_bg = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: 10.0,
                                        top: row_top + 1.0,
                                        right: w - 10.0,
                                        bottom: row_bottom - 1.0,
                                    },
                                    radiusX: 8.0,
                                    radiusY: 8.0,
                                };
                                dc.FillRoundedRectangle(&row_bg, &hover_brush);
                            }

                            // Pill switch
                            let sw_rect = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: 16.0,
                                    top: row_top + 12.0,
                                    right: 48.0,
                                    bottom: row_top + 30.0,
                                },
                                radiusX: 9.0,
                                radiusY: 9.0,
                            };
                            dc.FillRoundedRectangle(
                                &sw_rect,
                                if item.checked { &accent_brush } else { &btn_bg },
                            );
                            let knob_x = if item.checked { 39.0 } else { 25.0 };
                            dc.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: Vector2 {
                                        x: knob_x,
                                        y: row_top + 21.0,
                                    },
                                    radiusX: 6.5,
                                    radiusY: 6.5,
                                },
                                if item.checked {
                                    &accent_text_brush
                                } else {
                                    &text_brush
                                },
                            );

                            let name_u16: Vec<u16> = item.name.encode_utf16().collect();
                            let name_rect = D2D_RECT_F {
                                left: 56.0,
                                top: row_top + 4.0,
                                right: w - 16.0,
                                bottom: row_top + 22.0,
                            };
                            dc.DrawText(
                                &name_u16,
                                &self.row_name_format,
                                &name_rect,
                                &text_brush,
                                Default::default(),
                                Default::default(),
                            );

                            let reason_str = match &item.reason {
                                TidyReason::OldInstaller { age_days } => {
                                    format!("{age_days}d old installer")
                                }
                                TidyReason::Duplicate { original_name } => {
                                    format!("Duplicate of {original_name}")
                                }
                            };
                            let meta = format!("{}  •  {}", format_size(item.size_bytes), reason_str);
                            let meta_u16: Vec<u16> = meta.encode_utf16().collect();
                            let meta_rect = D2D_RECT_F {
                                left: 56.0,
                                top: row_top + 21.0,
                                right: w - 16.0,
                                bottom: row_bottom - 3.0,
                            };
                            dc.DrawText(
                                &meta_u16,
                                &self.subtitle_format,
                                &meta_rect,
                                &sub_brush,
                                Default::default(),
                                Default::default(),
                            );
                        }
                    }

                    // Footer buttons
                    let footer_top = h - 38.0;
                    let footer_bottom = h - 10.0;
                    let ticked_count = self.tidy_items.iter().filter(|c| c.checked).count();

                    let move_rect = D2D_RECT_F {
                        left: 12.0,
                        top: footer_top,
                        right: 172.0,
                        bottom: footer_bottom,
                    };
                    dc.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: move_rect,
                            radiusX: 14.0,
                            radiusY: 14.0,
                        },
                        if ticked_count > 0 { &accent_brush } else { &btn_disabled },
                    );
                    let move_lbl: Vec<u16> = if ticked_count > 0 {
                        format!("Move {ticked_count} to To review")
                    } else {
                        "Move to To review".to_string()
                    }
                    .encode_utf16()
                    .collect();
                    dc.DrawText(
                        &move_lbl,
                        &self.center_format,
                        &move_rect,
                        if ticked_count > 0 {
                            &accent_text_brush
                        } else {
                            &sub_brush
                        },
                        Default::default(),
                        Default::default(),
                    );

                    let undo_enabled = self
                        .last_move_batch
                        .as_ref()
                        .is_some_and(|b| !b.moves.is_empty());
                    let undo_rect = D2D_RECT_F {
                        left: 180.0,
                        top: footer_top,
                        right: 262.0,
                        bottom: footer_bottom,
                    };
                    dc.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: undo_rect,
                            radiusX: 14.0,
                            radiusY: 14.0,
                        },
                        if undo_enabled { &btn_bg } else { &btn_disabled },
                    );
                    let undo_lbl: Vec<u16> = "Undo".encode_utf16().collect();
                    dc.DrawText(
                        &undo_lbl,
                        &self.center_format,
                        &undo_rect,
                        if undo_enabled { &text_brush } else { &sub_brush },
                        Default::default(),
                        Default::default(),
                    );

                    let rescan_rect = D2D_RECT_F {
                        left: 270.0,
                        top: footer_top,
                        right: 348.0,
                        bottom: footer_bottom,
                    };
                    dc.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rescan_rect,
                            radiusX: 14.0,
                            radiusY: 14.0,
                        },
                        &btn_bg,
                    );
                    let rescan_lbl: Vec<u16> = "Rescan".encode_utf16().collect();
                    dc.DrawText(
                        &rescan_lbl,
                        &self.center_format,
                        &rescan_rect,
                        &text_brush,
                        Default::default(),
                        Default::default(),
                    );
                }

                PillTab::SlowPc => {
                    let btn_bg = dc.CreateSolidColorBrush(&to_d2d_color(pal.btn_bg), None)?;
                    let danger_bg =
                        dc.CreateSolidColorBrush(&to_d2d_color(pal.danger_bg), None)?;
                    let danger_text =
                        dc.CreateSolidColorBrush(&to_d2d_color(pal.danger_text), None)?;

                    let summary = if self.slow_loading {
                        "Checking CPU & memory..."
                    } else if let Some(rep) = &self.slow_report {
                        rep.summary.as_str()
                    } else {
                        "Click Refresh to inspect apps."
                    };
                    let sum_u16: Vec<u16> = summary.encode_utf16().collect();
                    let sum_rect = D2D_RECT_F {
                        left: 16.0,
                        top: 40.0,
                        right: w - 16.0,
                        bottom: 74.0,
                    };
                    dc.DrawText(
                        &sum_u16,
                        &self.wrap_format,
                        &sum_rect,
                        &text_brush,
                        Default::default(),
                        Default::default(),
                    );

                    if let Some(rep) = &self.slow_report {
                        let mem_hdr: Vec<u16> = "Top Memory".encode_utf16().collect();
                        dc.DrawText(
                            &mem_hdr,
                            &self.subtitle_format,
                            &D2D_RECT_F {
                                left: 16.0,
                                top: 76.0,
                                right: w - 16.0,
                                bottom: SLOW_MEM_TOP_DIP,
                            },
                            &sub_brush,
                            Default::default(),
                            Default::default(),
                        );
                        draw_slow_rows(
                            self,
                            &dc,
                            &rep.top_memory,
                            SLOW_MEM_TOP_DIP,
                            w,
                            true,
                            &self.row_name_format,
                            &self.center_format,
                            &self.subtitle_format,
                            &text_brush,
                            &sub_brush,
                            &btn_bg,
                            &accent_brush,
                        );

                        let cpu_hdr: Vec<u16> = "Top CPU".encode_utf16().collect();
                        dc.DrawText(
                            &cpu_hdr,
                            &self.subtitle_format,
                            &D2D_RECT_F {
                                left: 16.0,
                                top: 194.0,
                                right: w - 16.0,
                                bottom: SLOW_CPU_TOP_DIP,
                            },
                            &sub_brush,
                            Default::default(),
                            Default::default(),
                        );
                        draw_slow_rows(
                            self,
                            &dc,
                            &rep.top_cpu,
                            SLOW_CPU_TOP_DIP,
                            w,
                            false,
                            &self.row_name_format,
                            &self.center_format,
                            &self.subtitle_format,
                            &text_brush,
                            &sub_brush,
                            &btn_bg,
                            &accent_brush,
                        );
                    }

                    let footer_top = h - 40.0;
                    let footer_bottom = h - 10.0;
                    if let Some(pc) = &self.pending_close {
                        let ask: Vec<u16> = format!("Close {}?", pc.app_name)
                            .encode_utf16()
                            .collect();
                        dc.DrawText(
                            &ask,
                            &self.row_name_format,
                            &D2D_RECT_F {
                                left: 16.0,
                                top: footer_top,
                                right: 194.0,
                                bottom: footer_bottom,
                            },
                            &text_brush,
                            Default::default(),
                            Default::default(),
                        );

                        let confirm_rect = D2D_RECT_F {
                            left: 200.0,
                            top: footer_top,
                            right: 274.0,
                            bottom: footer_bottom,
                        };
                        dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: confirm_rect,
                                radiusX: 14.0,
                                radiusY: 14.0,
                            },
                            &danger_bg,
                        );
                        let confirm_lbl: Vec<u16> = "Confirm".encode_utf16().collect();
                        dc.DrawText(
                            &confirm_lbl,
                            &self.center_format,
                            &confirm_rect,
                            &danger_text,
                            Default::default(),
                            Default::default(),
                        );

                        let cancel_rect = D2D_RECT_F {
                            left: 280.0,
                            top: footer_top,
                            right: 348.0,
                            bottom: footer_bottom,
                        };
                        dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: cancel_rect,
                                radiusX: 14.0,
                                radiusY: 14.0,
                            },
                            &btn_bg,
                        );
                        let cancel_lbl: Vec<u16> = "Cancel".encode_utf16().collect();
                        dc.DrawText(
                            &cancel_lbl,
                            &self.center_format,
                            &cancel_rect,
                            &text_brush,
                            Default::default(),
                            Default::default(),
                        );
                    } else {
                        let ref_rect = D2D_RECT_F {
                            left: 12.0,
                            top: footer_top,
                            right: 104.0,
                            bottom: footer_bottom,
                        };
                        dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: ref_rect,
                                radiusX: 14.0,
                                radiusY: 14.0,
                            },
                            &accent_brush,
                        );
                        let ref_lbl: Vec<u16> = if self.slow_loading {
                            "Scanning..."
                        } else {
                            "Refresh"
                        }
                        .encode_utf16()
                        .collect();
                        dc.DrawText(
                            &ref_lbl,
                            &self.center_format,
                            &ref_rect,
                            &accent_text_brush,
                            Default::default(),
                            Default::default(),
                        );
                    }
                }

                PillTab::Eject => {
                    let btn_bg = dc.CreateSolidColorBrush(&to_d2d_color(pal.btn_bg), None)?;
                    let danger_bg =
                        dc.CreateSolidColorBrush(&to_d2d_color(pal.danger_bg), None)?;
                    let danger_text =
                        dc.CreateSolidColorBrush(&to_d2d_color(pal.danger_text), None)?;

                    let layout = eject_layout(self.eject_drives.len());

                    if self.eject_drives.is_empty() {
                        let none_u16: Vec<u16> = "No removable or USB drives detected."
                            .encode_utf16()
                            .collect();
                        dc.DrawText(
                            &none_u16,
                            &self.subtitle_format,
                            &D2D_RECT_F {
                                left: 16.0,
                                top: layout.drives_top,
                                right: w - 16.0,
                                bottom: layout.drives_top + EJECT_DRIVE_ROW_HEIGHT_DIP,
                            },
                            &sub_brush,
                            Default::default(),
                            Default::default(),
                        );
                    } else {
                        for (idx, drive) in self.eject_drives.iter().take(4).enumerate() {
                            let row_top =
                                layout.drives_top + (idx as f32) * EJECT_DRIVE_ROW_HEIGHT_DIP;
                            let row_bottom = row_top + EJECT_DRIVE_ROW_HEIGHT_DIP;
                            let drive_u16: Vec<u16> = drive.label.encode_utf16().collect();
                            dc.DrawText(
                                &drive_u16,
                                &self.row_name_format,
                                &D2D_RECT_F {
                                    left: 16.0,
                                    top: row_top,
                                    right: 268.0,
                                    bottom: row_bottom,
                                },
                                &text_brush,
                                Default::default(),
                                Default::default(),
                            );

                            let ej_rect = D2D_RECT_F {
                                left: 276.0,
                                top: row_top + 2.0,
                                right: 348.0,
                                bottom: row_bottom - 2.0,
                            };
                            dc.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: ej_rect,
                                    radiusX: 12.0,
                                    radiusY: 12.0,
                                },
                                &accent_brush,
                            );
                            let ej_lbl: Vec<u16> = "Eject".encode_utf16().collect();
                            dc.DrawText(
                                &ej_lbl,
                                &self.center_format,
                                &ej_rect,
                                &accent_text_brush,
                                Default::default(),
                                Default::default(),
                            );
                        }
                    }

                    let status_msg = if self.eject_loading {
                        if self.eject_admin_checked {
                            "Finding what's using it..."
                        } else {
                            "Ejecting drive..."
                        }
                    } else if let Some(res) = &self.eject_result {
                        res.message.as_str()
                    } else if self.eject_drives.is_empty() {
                        "Plug in a USB drive or memory card."
                    } else {
                        "Click Eject on a drive to safely disconnect it."
                    };
                    let status_u16: Vec<u16> = status_msg.encode_utf16().collect();
                    dc.DrawText(
                        &status_u16,
                        &self.wrap_format,
                        &D2D_RECT_F {
                            left: 16.0,
                            top: layout.status_top,
                            right: w - 16.0,
                            bottom: layout.status_bottom,
                        },
                        &sub_brush,
                        Default::default(),
                        Default::default(),
                    );

                    let can_find_with_admin = !self.eject_loading
                        && !self.eject_admin_checked
                        && self.eject_result.as_ref().is_some_and(|r| {
                            !r.ejected
                                && (r.blockers.is_empty()
                                    || r.blockers
                                        .iter()
                                        .any(|b| !has_resolved_file_or_folder(&b.detail)))
                        });

                    let has_blockers = self
                        .eject_result
                        .as_ref()
                        .is_some_and(|r| !r.blockers.is_empty());

                    if can_find_with_admin && !has_blockers {
                        let find_rect = D2D_RECT_F {
                            left: 16.0,
                            top: layout.blockers_top + 4.0,
                            right: 186.0,
                            bottom: layout.blockers_top + 32.0,
                        };
                        dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: find_rect,
                                radiusX: 14.0,
                                radiusY: 14.0,
                            },
                            &btn_bg,
                        );
                        let find_lbl: Vec<u16> = "Find what's using it".encode_utf16().collect();
                        dc.DrawText(
                            &find_lbl,
                            &self.center_format,
                            &find_rect,
                            &text_brush,
                            Default::default(),
                            Default::default(),
                        );
                    } else if let Some(res) = &self.eject_result {
                        for (idx, b) in res.blockers.iter().take(3).enumerate() {
                            let row_top = layout.blockers_top
                                + (idx as f32 * EJECT_BLOCKER_ROW_HEIGHT_DIP);
                            let row_bottom = row_top + EJECT_BLOCKER_ROW_HEIGHT_DIP;

                            let icon_key = format!("app:{}", b.app_name.to_ascii_lowercase());
                            self.draw_row_icon(
                                &dc,
                                &icon_key,
                                b.exe_path.as_deref(),
                                D2D_RECT_F {
                                    left: 16.0,
                                    top: row_top + 8.0,
                                    right: 34.0,
                                    bottom: row_top + 26.0,
                                },
                                &btn_bg,
                                &accent_brush,
                            );

                            let title = match b.pid {
                                Some(pid) => format!("{} (PID {})", b.app_name, pid),
                                None => b.app_name.clone(),
                            };
                            let title_u16: Vec<u16> = title.encode_utf16().collect();
                            dc.DrawText(
                                &title_u16,
                                &self.row_name_format,
                                &D2D_RECT_F {
                                    left: 42.0,
                                    top: row_top,
                                    right: 280.0,
                                    bottom: row_top + 18.0,
                                },
                                &text_brush,
                                Default::default(),
                                Default::default(),
                            );

                            let detail_u16: Vec<u16> = b.detail.encode_utf16().collect();
                            dc.DrawText(
                                &detail_u16,
                                &self.subtitle_format,
                                &D2D_RECT_F {
                                    left: 42.0,
                                    top: row_top + 17.0,
                                    right: 280.0,
                                    bottom: row_bottom,
                                },
                                &sub_brush,
                                Default::default(),
                                Default::default(),
                            );

                            let right_rect = D2D_RECT_F {
                                left: 288.0,
                                top: row_top + 5.0,
                                right: 348.0,
                                bottom: row_bottom - 5.0,
                            };
                            if b.is_system || b.pid.is_none() {
                                let sys_lbl: Vec<u16> =
                                    if b.is_system { "System" } else { "Info" }
                                        .encode_utf16()
                                        .collect();
                                dc.DrawText(
                                    &sys_lbl,
                                    &self.subtitle_format,
                                    &right_rect,
                                    &sub_brush,
                                    Default::default(),
                                    Default::default(),
                                );
                            } else {
                                dc.FillRoundedRectangle(
                                    &D2D1_ROUNDED_RECT {
                                        rect: right_rect,
                                        radiusX: 12.0,
                                        radiusY: 12.0,
                                    },
                                    &btn_bg,
                                );
                                let close_lbl: Vec<u16> = "Close".encode_utf16().collect();
                                dc.DrawText(
                                    &close_lbl,
                                    &self.center_format,
                                    &right_rect,
                                    &text_brush,
                                    Default::default(),
                                    Default::default(),
                                );
                            }
                        }
                    }

                    let footer_top = layout.footer_top;
                    let footer_bottom = h - 10.0;
                    if let Some(pc) = &self.pending_close {
                        let ask: Vec<u16> = format!("Close {}?", pc.app_name)
                            .encode_utf16()
                            .collect();
                        dc.DrawText(
                            &ask,
                            &self.row_name_format,
                            &D2D_RECT_F {
                                left: 16.0,
                                top: footer_top,
                                right: 194.0,
                                bottom: footer_bottom,
                            },
                            &text_brush,
                            Default::default(),
                            Default::default(),
                        );

                        let confirm_rect = D2D_RECT_F {
                            left: 200.0,
                            top: footer_top,
                            right: 274.0,
                            bottom: footer_bottom,
                        };
                        dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: confirm_rect,
                                radiusX: 14.0,
                                radiusY: 14.0,
                            },
                            &danger_bg,
                        );
                        let confirm_lbl: Vec<u16> = "Confirm".encode_utf16().collect();
                        dc.DrawText(
                            &confirm_lbl,
                            &self.center_format,
                            &confirm_rect,
                            &danger_text,
                            Default::default(),
                            Default::default(),
                        );

                        let cancel_rect = D2D_RECT_F {
                            left: 280.0,
                            top: footer_top,
                            right: 348.0,
                            bottom: footer_bottom,
                        };
                        dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: cancel_rect,
                                radiusX: 14.0,
                                radiusY: 14.0,
                            },
                            &btn_bg,
                        );
                        let cancel_lbl: Vec<u16> = "Cancel".encode_utf16().collect();
                        dc.DrawText(
                            &cancel_lbl,
                            &self.center_format,
                            &cancel_rect,
                            &text_brush,
                            Default::default(),
                            Default::default(),
                        );
                    } else if can_find_with_admin && has_blockers {
                        let find_rect = D2D_RECT_F {
                            left: 16.0,
                            top: footer_top,
                            right: 186.0,
                            bottom: footer_bottom,
                        };
                        dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: find_rect,
                                radiusX: 14.0,
                                radiusY: 14.0,
                            },
                            &btn_bg,
                        );
                        let find_lbl: Vec<u16> = "Find what's using it".encode_utf16().collect();
                        dc.DrawText(
                            &find_lbl,
                            &self.center_format,
                            &find_rect,
                            &text_brush,
                            Default::default(),
                            Default::default(),
                        );
                    }
                }
            }
        }

        dc.SetTransform(&Matrix3x2::identity());
        interop.EndDraw()?;
        Ok(())
    }}

    unsafe fn update_layout_and_redraw(&mut self) -> Result<()> { unsafe {
        let monitor = primary_monitor_rect();
        let count = match self.active_tab {
            PillTab::Recent => self.recent_files.len(),
            PillTab::TidyUp => self.tidy_items.len(),
            PillTab::SlowPc | PillTab::Eject => 0,
        };
        let collapsed_mode =
            resolve_collapsed_mode(self.minimized_for_max, self.hovering_thin_line);
        let has_news = self.current_closed_news().is_some();
        self.geom = compute_pill_geometry_with_popup(
            monitor,
            self.dpi,
            self.hovered,
            self.active_tab,
            count,
            self.settings.size.scale(),
            collapsed_mode,
            has_news,
            self.active_popup.is_some(),
        );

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

        let glass = self.is_glass_active();
        if let Some(bv) = &self.backdrop_visual {
            let _ = bv.SetIsVisible(glass);
            let _ = bv.SetSize(Vector2 {
                x: self.geom.width_px as f32,
                y: self.geom.height_px as f32,
            });
        }
        if let Some(bg_geom) = &self.backdrop_geom {
            let eff_scale = (self.dpi.max(96) as f32 / 96.0) * self.settings.size.scale();
            let r_px = self.geom.corner_radius_dip * eff_scale;
            let _ = bg_geom.SetSize(Vector2 {
                x: self.geom.width_px as f32,
                y: self.geom.height_px as f32,
            });
            let _ = bg_geom.SetCornerRadius(Vector2 { x: r_px, y: r_px });
        }

        self.draw()
    }}

    fn downloads_dir(&self) -> Option<&PathBuf> {
        self.known_folders
            .iter()
            .find(|(s, _)| *s == FolderSource::Downloads)
            .map(|(_, p)| p)
    }

    unsafe fn refresh_tidy_up(&mut self) {
        if let Some(dl) = self.downloads_dir().cloned() {
            self.tidy_items = scan_downloads_tidy_up(&dl, SystemTime::now());
            self.tidy_scanned = true;
        }
    }

    unsafe fn start_eject_check(&mut self, drive_letter: char, try_eject: bool, use_admin: bool) {
        if self.eject_loading {
            return;
        }
        self.eject_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.eject_rx = Some(rx);
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let res = if use_admin {
                run_elevated_eject_helper(drive_letter)
            } else {
                check_and_try_eject(drive_letter, try_eject)
            };
            let _ = tx.send(res);
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut c_void)),
                    WM_APP_EJECT_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    unsafe fn start_slow_pc_scan(&mut self) {
        if self.slow_loading {
            return;
        }
        self.slow_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.slow_rx = Some(rx);
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let report = sample_slow_pc();
            let _ = tx.send(report);
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut c_void)),
                    WM_APP_SLOW_PC_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    unsafe fn show_popup(&mut self, ev: PopupEvent) { unsafe {
        if !should_show_popup(
            self.settings.popups_enabled,
            self.hidden_for_fullscreen,
            self.hovered,
        ) {
            return;
        }
        self.active_popup = Some(ev);
        SetTimer(Some(self.hwnd), POPUP_TIMER_ID, 4000, None);
        let _ = self.update_layout_and_redraw();
    }}

    unsafe fn refresh_recent_files(&mut self, from_watcher: bool) { unsafe {
        self.recent_files = scan_recent_files(&self.known_folders, MAX_RECENT_FILES);
        let mut new_dl_popup = None;
        if from_watcher {
            if let Some(dl_dir) = self.downloads_dir() {
                let current_all = scan_download_paths(dl_dir);
                if let Some(new_dl) = detect_new_download(
                    &mut self.seen_download_paths,
                    &self.recent_files,
                    &current_all,
                ) {
                    self.news_new_download = Some(new_dl.name.clone());
                    SetTimer(Some(self.hwnd), NEWS_CLEAR_TIMER_ID, 10_000, None);
                    new_dl_popup = Some(PopupEvent::DownloadFinished {
                        name: new_dl.name,
                        path: new_dl.path,
                    });
                }
            }
        }
        if self.hovered && self.active_tab == PillTab::Recent {
            self.hovered_row = None;
            let _ = self.update_layout_and_redraw();
        } else if let Some(ev) = new_dl_popup {
            self.show_popup(ev);
            if self.active_popup.is_none() && !self.hovered {
                let _ = self.update_layout_and_redraw();
            }
        } else if from_watcher && !self.hovered {
            let _ = self.update_layout_and_redraw();
        }
    }}

    unsafe fn open_pill(&mut self) { unsafe {
        if self.active_popup.take().is_some() {
            let _ = KillTimer(Some(self.hwnd), POPUP_TIMER_ID);
        }
        if self.open_timer_active {
            let _ = KillTimer(Some(self.hwnd), OPEN_DELAY_TIMER_ID);
            self.open_timer_active = false;
        }
        if self.close_timer_active {
            let _ = KillTimer(Some(self.hwnd), CLOSE_DELAY_TIMER_ID);
            self.close_timer_active = false;
        }
        if !self.hovered {
            self.hovered = true;
            match self.active_tab {
                PillTab::Recent => {
                    self.news_new_download = None;
                    self.refresh_recent_files(false);
                }
                PillTab::TidyUp if !self.tidy_scanned => self.refresh_tidy_up(),
                PillTab::SlowPc if self.slow_report.is_none() => self.start_slow_pc_scan(),
                PillTab::Eject => {
                    self.eject_drives = list_removable_drives();
                }
                _ => {}
            }
            let _ = self.update_layout_and_redraw();
        }
    }}

    unsafe fn close_pill(&mut self) { unsafe {
        if self.open_timer_active {
            let _ = KillTimer(Some(self.hwnd), OPEN_DELAY_TIMER_ID);
            self.open_timer_active = false;
        }
        if self.close_timer_active {
            let _ = KillTimer(Some(self.hwnd), CLOSE_DELAY_TIMER_ID);
            self.close_timer_active = false;
        }
        if self.hovered {
            self.hovered = false;
            self.hovered_row = None;
            self.drag_candidate = None;
            let _ = self.update_layout_and_redraw();
        }
    }}

    unsafe fn check_fullscreen(&mut self) { unsafe {
        if !self.settings.hide_in_fullscreen {
            if self.hidden_for_fullscreen {
                self.hidden_for_fullscreen = false;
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
            return;
        }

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
                if self.active_popup.take().is_some() {
                    let _ = KillTimer(Some(self.hwnd), POPUP_TIMER_ID);
                }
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

        if !self.hidden_for_fullscreen {
            let max_on_mon = has_maximized_window_on_monitor(self.hwnd);
            if max_on_mon != self.minimized_for_max {
                self.minimized_for_max = max_on_mon;
                if !self.hovered {
                    let _ = self.update_layout_and_redraw();
                }
            }
        }
    }}

    unsafe fn draw_row_icon(
        &self,
        dc: &ID2D1DeviceContext,
        key: &str,
        path: Option<&Path>,
        rect: D2D_RECT_F,
        fallback_bg: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
        accent_brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    ) {
        unsafe {
            if let Some(p) = path {
                if let Some(bmp) = self.icon_bitmaps.borrow().get(key) {
                    ID2D1RenderTarget::DrawBitmap(
                        dc,
                        bmp,
                        Some(&rect),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                    return;
                }

                let cached_decoded = self.icon_cache.borrow().get(key).cloned();
                match cached_decoded {
                    Some(Some(decoded)) => {
                        let props = D2D1_BITMAP_PROPERTIES {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: 96.0,
                            dpiY: 96.0,
                        };
                        if let Ok(bmp) = ID2D1RenderTarget::CreateBitmap(
                            dc,
                            D2D_SIZE_U {
                                width: decoded.width,
                                height: decoded.height,
                            },
                            Some(decoded.bgra_premul.as_ptr() as *const c_void),
                            decoded.width * 4,
                            &props,
                        ) {
                            ID2D1RenderTarget::DrawBitmap(
                                dc,
                                &bmp,
                                Some(&rect),
                                1.0,
                                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                            self.icon_bitmaps.borrow_mut().insert(key.to_string(), bmp);
                            return;
                        }
                    }
                    Some(None) => {}
                    None => {
                        self.icon_cache.borrow_mut().insert(key.to_string(), None);
                        let _ = self.icon_req_tx.send((key.to_string(), p.to_path_buf()));
                    }
                }
            }

            // Fallback icon: crisp rounded badge with a subtle inner accent mark
            dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: 4.0,
                    radiusY: 4.0,
                },
                fallback_bg,
            );
            let pad = 4.0;
            dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: rect.left + pad,
                        top: rect.top + pad,
                        right: rect.right - pad,
                        bottom: rect.top + pad + 3.0,
                    },
                    radiusX: 1.5,
                    radiusY: 1.5,
                },
                accent_brush,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_slow_rows(
    app: &PillApp,
    dc: &ID2D1DeviceContext,
    items: &[AppUsage],
    top_dip: f32,
    w: f32,
    is_memory: bool,
    name_format: &IDWriteTextFormat,
    center_format: &IDWriteTextFormat,
    sub_format: &IDWriteTextFormat,
    text_brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    sub_brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    btn_bg: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    accent_brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
) {
    unsafe {
        for (idx, item) in items.iter().take(3).enumerate() {
            let row_top = top_dip + (idx as f32 * SLOW_ROW_HEIGHT_DIP);
            let row_bottom = row_top + SLOW_ROW_HEIGHT_DIP;

            let icon_key = format!("app:{}", item.display_name.to_ascii_lowercase());
            app.draw_row_icon(
                dc,
                &icon_key,
                item.exe_path.as_deref(),
                D2D_RECT_F {
                    left: 16.0,
                    top: row_top + 7.0,
                    right: 34.0,
                    bottom: row_top + 25.0,
                },
                btn_bg,
                accent_brush,
            );

            let metric = if is_memory {
                format_size(item.memory_bytes)
            } else {
                format!("{:.1}% CPU", item.cpu_percent)
            };
            let label = if item.pids.len() > 1 {
                format!("{} ({})  •  {}", item.display_name, item.pids.len(), metric)
            } else {
                format!("{}  •  {}", item.display_name, metric)
            };
            let label_u16: Vec<u16> = label.encode_utf16().collect();
            dc.DrawText(
                &label_u16,
                name_format,
                &D2D_RECT_F {
                    left: 42.0,
                    top: row_top,
                    right: w - 78.0,
                    bottom: row_bottom,
                },
                text_brush,
                Default::default(),
                Default::default(),
            );

            let right_rect = D2D_RECT_F {
                left: 288.0,
                top: row_top + 4.0,
                right: 348.0,
                bottom: row_bottom - 4.0,
            };
            if item.is_system {
                let sys_lbl: Vec<u16> = "System".encode_utf16().collect();
                dc.DrawText(
                    &sys_lbl,
                    sub_format,
                    &right_rect,
                    sub_brush,
                    Default::default(),
                    Default::default(),
                );
            } else {
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: right_rect,
                        radiusX: 12.0,
                        radiusY: 12.0,
                    },
                    btn_bg,
                );
                let close_lbl: Vec<u16> = "Close".encode_utf16().collect();
                dc.DrawText(
                    &close_lbl,
                    center_format,
                    &right_rect,
                    text_brush,
                    Default::default(),
                    Default::default(),
                );
            }
        }
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _ = OleInitialize(None);

        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("HelperPillWindowClass");

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: windows::Win32::UI::WindowsAndMessaging::WNDCLASS_STYLES(0x0002_0000),
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let monitor = primary_monitor_rect();
        // Initial geometry at 96 DPI, then immediately refined once HWND exists.
        let initial_geom = compute_pill_geometry_for_tab(monitor, 96, false, PillTab::Recent, 0);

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
        let use_host_backdrop: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            &use_host_backdrop as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
        let geom = compute_pill_geometry_for_tab(monitor, dpi, false, PillTab::Recent, 0);
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            geom.x,
            geom.y,
            geom.width_px,
            geom.height_px,
            SWP_NOACTIVATE,
        )?;

        let mut app = Box::new(PillApp::new(hwnd, dpi, geom)?);
        let _ = app.update_layout_and_redraw();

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

        WM_LBUTTONDOWN => {
            if !app.hovered {
                if let Some(popup) = app.active_popup.clone() {
                    let x_px = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let scale = 96.0 / (app.dpi.max(96) as f32 * app.settings.size.scale());
                    let x_dip = x_px as f32 * scale;
                    let y_dip = y_px as f32 * scale;
                    if hit_test_popup_action(x_dip, y_dip) {
                        app.active_popup = None;
                        let _ = KillTimer(Some(hwnd), POPUP_TIMER_ID);
                        match popup {
                            PopupEvent::DownloadFinished { path, .. } => {
                                open_file(&path);
                                let _ = app.update_layout_and_redraw();
                            }
                            PopupEvent::UsbDrivePlugged { letter, .. } => {
                                app.active_tab = PillTab::Eject;
                                app.eject_drives = list_removable_drives();
                                app.eject_active_letter = Some(letter);
                                app.eject_admin_checked = false;
                                app.open_pill();
                                app.start_eject_check(letter, true, false);
                            }
                        }
                        return LRESULT(0);
                    }
                }
                if app.settings.open_mode == OpenMode::Click {
                    app.open_pill();
                }
                return LRESULT(0);
            }
            if app.hovered {
                let x_px = (lparam.0 & 0xFFFF) as i16 as i32;
                let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let scale = 96.0 / (app.dpi.max(96) as f32 * app.settings.size.scale());
                let x_dip = x_px as f32 * scale;
                let y_dip = y_px as f32 * scale;

                if let Some(tab) = hit_test_tab_bar(x_dip, y_dip) {
                    if tab != app.active_tab {
                        app.active_tab = tab;
                        app.hovered_row = None;
                        app.drag_candidate = None;
                        app.pending_close = None;
                        if tab == PillTab::Recent {
                            app.news_new_download = None;
                        } else if tab == PillTab::TidyUp && !app.tidy_scanned {
                            app.refresh_tidy_up();
                        } else if tab == PillTab::SlowPc && app.slow_report.is_none() {
                            app.start_slow_pc_scan();
                        } else if tab == PillTab::Eject {
                            app.eject_drives = list_removable_drives();
                        }
                        let _ = app.update_layout_and_redraw();
                    }
                    return LRESULT(0);
                }

                match app.active_tab {
                    PillTab::Recent if !app.recent_files.is_empty() => {
                        if let Some(idx) = hit_test_recent_file_row(y_dip, app.recent_files.len()) {
                            app.drag_candidate = Some((idx, x_px, y_px));
                        }
                    }
                    PillTab::TidyUp => {
                        if let Some(idx) = hit_test_tidy_row(y_dip, app.tidy_items.len()) {
                            app.tidy_items[idx].checked = !app.tidy_items[idx].checked;
                            let _ = app.draw();
                        } else if let Some(action) =
                            hit_test_tidy_action(x_dip, y_dip, app.geom.height_dip)
                        {
                            match action {
                                TidyAction::MoveToReview => {
                                    let paths: Vec<PathBuf> = app
                                        .tidy_items
                                        .iter()
                                        .filter(|c| c.checked)
                                        .map(|c| c.path.clone())
                                        .collect();
                                    if !paths.is_empty() {
                                        if let Some(dl) = app.downloads_dir().cloned() {
                                            let res = move_to_review(&dl, &paths);
                                            let moved = res.batch.moves.len();
                                            if moved > 0 {
                                                app.last_move_batch = Some(res.batch);
                                            }
                                            let failed_names: Vec<String> = res
                                                .failures
                                                .iter()
                                                .map(|f| {
                                                    let name = f
                                                        .path
                                                        .file_name()
                                                        .and_then(|n| n.to_str())
                                                        .unwrap_or("file");
                                                    format!("{name} ({})", f.error)
                                                })
                                                .collect();
                                            let mut status = if failed_names.is_empty() {
                                                format!(
                                                    "Moved {moved} file(s) to Downloads\\To review"
                                                )
                                            } else if moved > 0 {
                                                format!(
                                                    "Moved {moved}; failed: {}",
                                                    failed_names.join(", ")
                                                )
                                            } else {
                                                format!("Move failed: {}", failed_names.join(", "))
                                            };
                                            if res.log_error.is_some() {
                                                status.push_str(" (log write failed)");
                                            }
                                            app.tidy_status = Some(status);
                                            app.refresh_tidy_up();
                                            app.recent_files = scan_recent_files(
                                                &app.known_folders,
                                                MAX_RECENT_FILES,
                                            );
                                            let _ = app.update_layout_and_redraw();
                                        }
                                    }
                                }
                                TidyAction::Undo => {
                                    if let Some(batch) = app.last_move_batch.take() {
                                        if let Some(dl) = app.downloads_dir().cloned() {
                                            let res = undo_move_batch(&dl, &batch);
                                            let restored_count = res.restored.len();
                                            for restored_path in &res.restored {
                                                app.seen_download_paths
                                                    .insert(restored_path.clone());
                                            }
                                            if !res.remaining.moves.is_empty() {
                                                app.last_move_batch = Some(res.remaining);
                                            }
                                            let status = if res.failures.is_empty() {
                                                format!(
                                                    "Restored {restored_count} file(s) from To review"
                                                )
                                            } else {
                                                let err_list: Vec<String> = res
                                                    .failures
                                                    .iter()
                                                    .map(|f| {
                                                        let name = f
                                                            .path
                                                            .file_name()
                                                            .and_then(|n| n.to_str())
                                                            .unwrap_or("file");
                                                        format!("{name}: {}", f.error)
                                                    })
                                                    .collect();
                                                if restored_count > 0 {
                                                    format!(
                                                        "Restored {restored_count}; retry needed: {}",
                                                        err_list.join(", ")
                                                    )
                                                } else {
                                                    format!(
                                                        "Undo failed: {}",
                                                        err_list.join(", ")
                                                    )
                                                }
                                            };
                                            app.tidy_status = Some(status);
                                            app.refresh_tidy_up();
                                            app.recent_files = scan_recent_files(
                                                &app.known_folders,
                                                MAX_RECENT_FILES,
                                            );
                                            let _ = app.update_layout_and_redraw();
                                        } else {
                                            app.last_move_batch = Some(batch);
                                        }
                                    }
                                }
                                TidyAction::Rescan => {
                                    app.tidy_status = None;
                                    app.refresh_tidy_up();
                                    let _ = app.update_layout_and_redraw();
                                }
                            }
                        }
                    }
                    PillTab::SlowPc => {
                        let (mem_count, cpu_count) = app
                            .slow_report
                            .as_ref()
                            .map(|r| (r.top_memory.len(), r.top_cpu.len()))
                            .unwrap_or((0, 0));
                        if let Some(hit) = hit_test_slow_pc(
                            x_dip,
                            y_dip,
                            mem_count,
                            cpu_count,
                            app.pending_close.is_some(),
                        ) {
                            match hit {
                                SlowPcHit::CloseMemoryRow(idx) => {
                                    if let Some(item) = app
                                        .slow_report
                                        .as_ref()
                                        .and_then(|r| r.top_memory.get(idx))
                                    {
                                        if !item.is_system {
                                            app.pending_close = Some(PendingClose {
                                                app_name: item.display_name.clone(),
                                                pids: item.pids.clone(),
                                            });
                                            let _ = app.draw();
                                        }
                                    }
                                }
                                SlowPcHit::CloseCpuRow(idx) => {
                                    if let Some(item) = app
                                        .slow_report
                                        .as_ref()
                                        .and_then(|r| r.top_cpu.get(idx))
                                    {
                                        if !item.is_system {
                                            app.pending_close = Some(PendingClose {
                                                app_name: item.display_name.clone(),
                                                pids: item.pids.clone(),
                                            });
                                            let _ = app.draw();
                                        }
                                    }
                                }
                                SlowPcHit::ConfirmClose => {
                                    if let Some(pc) = app.pending_close.take() {
                                        close_app_gracefully(&pc.pids);
                                        app.start_slow_pc_scan();
                                        let _ = app.draw();
                                    }
                                }
                                SlowPcHit::CancelClose => {
                                    app.pending_close = None;
                                    let _ = app.draw();
                                }
                                SlowPcHit::Refresh => {
                                    app.pending_close = None;
                                    app.start_slow_pc_scan();
                                    let _ = app.draw();
                                }
                            }
                        }
                    }
                    PillTab::Eject => {
                        let blocker_count = app
                            .eject_result
                            .as_ref()
                            .map(|r| r.blockers.len())
                            .unwrap_or(0);
                        let can_find_with_admin = !app.eject_loading
                            && !app.eject_admin_checked
                            && app.eject_result.as_ref().is_some_and(|r| {
                                !r.ejected
                                    && (r.blockers.is_empty()
                                        || r.blockers
                                            .iter()
                                            .any(|b| !has_resolved_file_or_folder(&b.detail)))
                            });
                        if let Some(hit) = hit_test_eject(
                            x_dip,
                            y_dip,
                            app.eject_drives.len(),
                            blocker_count,
                            can_find_with_admin,
                            app.pending_close.is_some(),
                        ) {
                            match hit {
                                EjectHit::EjectDrive(idx) => {
                                    if let Some(d) = app.eject_drives.get(idx) {
                                        let letter = d.letter;
                                        app.pending_close = None;
                                        app.eject_admin_checked = false;
                                        app.eject_active_letter = Some(letter);
                                        app.start_eject_check(letter, true, false);
                                        let _ = app.draw();
                                    }
                                }
                                EjectHit::FindWithAdmin => {
                                    if let Some(letter) = app
                                        .eject_active_letter
                                        .or_else(|| app.eject_result.as_ref().map(|r| r.drive_letter))
                                    {
                                        app.pending_close = None;
                                        app.eject_admin_checked = true;
                                        app.start_eject_check(letter, false, true);
                                        let _ = app.draw();
                                    }
                                }
                                EjectHit::CloseBlocker(idx) => {
                                    if let Some(b) = app
                                        .eject_result
                                        .as_ref()
                                        .and_then(|r| r.blockers.get(idx))
                                    {
                                        if !b.is_system {
                                            if let Some(pid) = b.pid {
                                                app.pending_close = Some(PendingClose {
                                                    app_name: b.app_name.clone(),
                                                    pids: vec![pid],
                                                });
                                                let _ = app.draw();
                                            }
                                        }
                                    }
                                }
                                EjectHit::ConfirmClose => {
                                    if let Some(pc) = app.pending_close.take() {
                                        close_app_gracefully(&pc.pids);
                                        if let Some(letter) = app
                                            .eject_active_letter
                                            .or_else(|| app.eject_drives.first().map(|d| d.letter))
                                        {
                                            app.eject_admin_checked = false;
                                            app.start_eject_check(letter, true, false);
                                        }
                                        let _ = app.draw();
                                    }
                                }
                                EjectHit::CancelClose => {
                                    app.pending_close = None;
                                    let _ = app.draw();
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }

        WM_LBUTTONUP => {
            if let Some((idx, _, _)) = app.drag_candidate.take() {
                if let Some(item) = app.recent_files.get(idx) {
                    open_file(&item.path);
                }
            }
            LRESULT(0)
        }

        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP => LRESULT(0),

        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as i32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

            if let Some((idx, sx, sy)) = app.drag_candidate {
                let drag_x = GetSystemMetrics(SM_CXDRAG).max(4);
                let drag_y = GetSystemMetrics(SM_CYDRAG).max(4);
                if (x_px - sx).abs() >= drag_x || (y_px - sy).abs() >= drag_y {
                    app.drag_candidate = None;
                    if let Some(path) = app.recent_files.get(idx).map(|f| f.path.clone()) {
                        let _ = drag_drop_file(&path);
                    }
                    let mut pt = POINT::default();
                    let mut rect = RECT::default();
                    let still_inside = GetCursorPos(&mut pt).is_ok()
                        && GetWindowRect(hwnd, &mut rect).is_ok()
                        && PtInRect(&rect, pt).as_bool();
                    if !still_inside && app.hovered {
                        app.hovered = false;
                        app.hovered_row = None;
                        app.tracking_leave = false;
                        let _ = app.update_layout_and_redraw();
                    }
                    return LRESULT(0);
                }
            }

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
            if app.close_timer_active {
                let _ = KillTimer(Some(hwnd), CLOSE_DELAY_TIMER_ID);
                app.close_timer_active = false;
            }
            if !app.hovered {
                if app.minimized_for_max && !app.hovering_thin_line {
                    app.hovering_thin_line = true;
                    let _ = app.update_layout_and_redraw();
                }
                if app.settings.open_mode == OpenMode::Hover && !app.open_timer_active {
                    SetTimer(
                        Some(hwnd),
                        OPEN_DELAY_TIMER_ID,
                        app.settings.delay.open_ms(),
                        None,
                    );
                    app.open_timer_active = true;
                }
            } else {
                let y_dip =
                    y_px as f32 * 96.0 / (app.dpi.max(96) as f32 * app.settings.size.scale());
                let new_row = match app.active_tab {
                    PillTab::Recent => hit_test_recent_file_row(y_dip, app.recent_files.len()),
                    PillTab::TidyUp => hit_test_tidy_row(y_dip, app.tidy_items.len()),
                    PillTab::SlowPc | PillTab::Eject => None,
                };
                if new_row != app.hovered_row {
                    app.hovered_row = new_row;
                    let _ = app.draw();
                }
            }
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            app.tracking_leave = false;
            app.drag_candidate = None;
            if app.hovering_thin_line {
                app.hovering_thin_line = false;
                if !app.hovered && app.minimized_for_max {
                    let _ = app.update_layout_and_redraw();
                }
            }
            if app.open_timer_active {
                let _ = KillTimer(Some(hwnd), OPEN_DELAY_TIMER_ID);
                app.open_timer_active = false;
            }
            if app.hovered && !app.close_timer_active {
                SetTimer(
                    Some(hwnd),
                    CLOSE_DELAY_TIMER_ID,
                    app.settings.delay.close_ms(),
                    None,
                );
                app.close_timer_active = true;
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
            } else if wparam.0 == FILES_DEBOUNCE_TIMER_ID {
                let _ = KillTimer(Some(hwnd), FILES_DEBOUNCE_TIMER_ID);
                app.refresh_recent_files(true);
            } else if wparam.0 == NEWS_CLEAR_TIMER_ID {
                let _ = KillTimer(Some(hwnd), NEWS_CLEAR_TIMER_ID);
                app.news_safe_unplug = None;
                app.news_new_download = None;
                if !app.hovered {
                    let _ = app.update_layout_and_redraw();
                }
            } else if wparam.0 == POPUP_TIMER_ID {
                let _ = KillTimer(Some(hwnd), POPUP_TIMER_ID);
                if app.active_popup.take().is_some() && !app.hovered {
                    let _ = app.update_layout_and_redraw();
                }
            } else if wparam.0 == OPEN_DELAY_TIMER_ID {
                let _ = KillTimer(Some(hwnd), OPEN_DELAY_TIMER_ID);
                app.open_timer_active = false;
                if !app.hovered && app.settings.open_mode == OpenMode::Hover {
                    let mut pt = POINT::default();
                    let mut rect = RECT::default();
                    if GetCursorPos(&mut pt).is_ok()
                        && GetWindowRect(hwnd, &mut rect).is_ok()
                        && PtInRect(&rect, pt).as_bool()
                    {
                        app.open_pill();
                    }
                }
            } else if wparam.0 == CLOSE_DELAY_TIMER_ID {
                let _ = KillTimer(Some(hwnd), CLOSE_DELAY_TIMER_ID);
                app.close_timer_active = false;
                if app.hovered {
                    let mut pt = POINT::default();
                    let mut rect = RECT::default();
                    let inside = GetCursorPos(&mut pt).is_ok()
                        && GetWindowRect(hwnd, &mut rect).is_ok()
                        && PtInRect(&rect, pt).as_bool();
                    if !inside {
                        app.close_pill();
                    }
                }
            }
            LRESULT(0)
        }

        WM_APP_FOREGROUND_CHANGED => {
            app.check_fullscreen();
            LRESULT(0)
        }

        WM_APP_FILES_CHANGED => {
            SetTimer(Some(hwnd), FILES_DEBOUNCE_TIMER_ID, 250, None);
            LRESULT(0)
        }

        WM_APP_SLOW_PC_READY => {
            app.slow_loading = false;
            if let Some(rx) = &app.slow_rx {
                if let Ok(report) = rx.try_recv() {
                    app.slow_report = Some(report);
                }
            }
            if app.hovered && app.active_tab == PillTab::SlowPc {
                let _ = app.draw();
            }
            LRESULT(0)
        }

        WM_APP_EJECT_READY => {
            app.eject_loading = false;
            if let Some(rx) = &app.eject_rx {
                if let Ok(res) = rx.try_recv() {
                    if res.ejected {
                        app.eject_drives = list_removable_drives();
                        app.news_safe_unplug = Some(res.drive_letter);
                        SetTimer(Some(hwnd), NEWS_CLEAR_TIMER_ID, 10_000, None);
                    }
                    app.eject_result = Some(res);
                }
            }
            if app.hovered && app.active_tab == PillTab::Eject {
                let _ = app.draw();
            } else if !app.hovered {
                let _ = app.update_layout_and_redraw();
            }
            LRESULT(0)
        }

        WM_APP_ICONS_READY => {
            {
                let mut cache = app.icon_cache.borrow_mut();
                while let Ok((key, icon)) = app.icon_res_rx.try_recv() {
                    cache.insert(key, icon);
                }
            }
            if app.hovered
                && matches!(
                    app.active_tab,
                    PillTab::Recent | PillTab::SlowPc | PillTab::Eject
                )
            {
                let _ = app.draw();
            }
            LRESULT(0)
        }

        WM_DEVICECHANGE => {
            let prev_letters: Vec<char> = app.eject_drives.iter().map(|d| d.letter).collect();
            let new_drives = list_removable_drives();
            let newly_plugged = new_drives
                .iter()
                .find(|d| !prev_letters.contains(&d.letter))
                .cloned();
            app.eject_drives = new_drives;
            app.news_safe_unplug = None;
            if let Some(d) = newly_plugged {
                app.show_popup(PopupEvent::UsbDrivePlugged {
                    letter: d.letter,
                    label: d.label,
                });
            }
            if app.hovered && app.active_tab == PillTab::Eject {
                let _ = app.draw();
            } else if !app.hovered && app.active_popup.is_none() {
                let _ = app.update_layout_and_redraw();
            }
            LRESULT(0)
        }

        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            let _ = app.update_layout_and_redraw();
            LRESULT(0)
        }

        WM_APP_OPEN_SETTINGS => {
            let icon = load_app_tray_icon().unwrap_or_default();
            app.settings_hwnd =
                open_or_focus_settings(hwnd, app.settings.clone(), app.settings_hwnd, icon);
            LRESULT(0)
        }

        WM_APP_SETTINGS_RELOAD => {
            let mut reloaded = load_settings();
            reloaded.start_with_windows = is_start_with_windows_enabled();
            app.settings = reloaded;
            if app.settings.open_mode == OpenMode::Click && app.open_timer_active {
                let _ = KillTimer(Some(hwnd), OPEN_DELAY_TIMER_ID);
                app.open_timer_active = false;
            }
            let _ = app.root_visual.SetOpacity(app.settings.opacity.alpha());
            app.check_fullscreen();
            let _ = app.update_layout_and_redraw();
            LRESULT(0)
        }

        WM_APP_SETTINGS_CLOSED => {
            app.settings_hwnd = None;
            LRESULT(0)
        }

        WM_APP_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU || event == WM_LBUTTONUP {
                show_tray_menu(hwnd, app);
            }
            LRESULT(0)
        }

        WM_DESTROY => {
            if let Some(shwnd) = app.settings_hwnd.take() {
                let _ = DestroyWindow(shwnd);
            }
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

unsafe fn has_maximized_window_on_monitor(pill_hwnd: HWND) -> bool { unsafe {
    struct MaxSearch {
        pill_hwnd: HWND,
        pill_mon_isize: isize,
        found: bool,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows_core::BOOL { unsafe {
        let state = &mut *(lparam.0 as *mut MaxSearch);
        if hwnd == state.pill_hwnd
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || !IsZoomed(hwnd).as_bool()
        {
            return windows_core::BOOL(1);
        }

        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return windows_core::BOOL(1);
        }

        let mut class_buf = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut class_buf);
        if len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
            if is_shell_desktop_class(&class_name) {
                return windows_core::BOOL(1);
            }
        }

        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if hmon.0 as isize == state.pill_mon_isize {
            state.found = true;
            return windows_core::BOOL(0);
        }
        windows_core::BOOL(1)
    }}

    let pill_mon = MonitorFromWindow(pill_hwnd, MONITOR_DEFAULTTONEAREST);
    let mut state = MaxSearch {
        pill_hwnd,
        pill_mon_isize: pill_mon.0 as isize,
        found: false,
    };
    let _ = EnumWindows(
        Some(enum_proc),
        LPARAM(&mut state as *mut MaxSearch as isize),
    );
    state.found
}}

unsafe fn is_foreground_window_fullscreen(pill_hwnd: HWND) -> bool { unsafe {
    let fg = GetForegroundWindow();
    if fg.0.is_null() || fg == pill_hwnd {
        return false;
    }
    if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
        return false;
    }

    // A maximised window with a title bar should shrink the pill to a thin line, not hide it.
    let style = GetWindowLongPtrW(fg, GWL_STYLE);
    if IsZoomed(fg).as_bool() && (style & WS_CAPTION.0 as isize) == WS_CAPTION.0 as isize {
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

unsafe fn load_app_tray_icon() -> Result<HICON> { unsafe {
    let hinst = GetModuleHandleW(None)?;
    let cx = GetSystemMetrics(SM_CXSMICON).max(16);
    let cy = GetSystemMetrics(SM_CYSMICON).max(16);
    if let Ok(handle) = LoadImageW(
        Some(hinst.into()),
        PCWSTR(1 as *const u16),
        IMAGE_ICON,
        cx,
        cy,
        LR_DEFAULTCOLOR,
    ) {
        if !handle.0.is_null() {
            return Ok(HICON(handle.0));
        }
    }
    LoadIconW(None, IDI_APPLICATION)
}}

unsafe fn add_tray_icon(hwnd: HWND) -> Result<()> { unsafe {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: load_app_tray_icon()?,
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

unsafe fn show_tray_menu(hwnd: HWND, app: &mut PillApp) { unsafe {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let _ = AppendMenuW(menu, MF_STRING, IDM_SETTINGS as usize, w!("Settings"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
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

    match cmd.0 as u32 {
        IDM_SETTINGS => {
            let icon = load_app_tray_icon().unwrap_or_default();
            app.settings_hwnd =
                open_or_focus_settings(hwnd, app.settings.clone(), app.settings_hwnd, icon);
        }
        IDM_QUIT => {
            let _ = DestroyWindow(hwnd);
        }
        _ => {}
    }
}}
