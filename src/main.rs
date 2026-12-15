#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod media;
mod renderer;
mod telemetry;
mod ui;
mod win32;

use config::{theme_path, AppConfig, MonitorMode, ThemeConfig};
use renderer::gdi_renderer::{GdiBackbuffer, SharedProviders};
use renderer::procedural_assets::ensure_default_cyberpunk_assets;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static NEEDS_REATTACH: AtomicBool = AtomicBool::new(false);

const WM_DISPLAYCHANGE: u32 = 0x007E;
const WM_POWERBROADCAST: u32 = 0x0218;
const PBT_APMRESUMESUSPEND: usize = 0x0007;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
use ui::tray::{AppTray, TrayAction};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetParent, GetWindowLongPtrW, IsWindowVisible, PeekMessageW,
    PostQuitMessage, RegisterClassW, SetWindowLongPtrW, TranslateMessage, CW_USEDEFAULT,
    GWLP_USERDATA, MSG, PM_REMOVE, SW_SHOWNOACTIVATE, WM_DESTROY, WM_ERASEBKGND, WM_PAINT,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};

struct MonitorCanvas {
    hwnd: HWND,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    backbuffer: GdiBackbuffer,
}

struct EyesDragState {
    active: bool,
    monitor_idx: usize,
    start_cursor: POINT,
    start_rect_x: f32,
    start_rect_y: f32,
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const GdiBackbuffer;
            if !ptr.is_null() {
                (*ptr).blit_to_dc(hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wparam.0 == PBT_APMRESUMEAUTOMATIC || wparam.0 == PBT_APMRESUMESUSPEND {
                NEEDS_REATTACH.store(true, Ordering::Relaxed);
            }
            LRESULT(1)
        }
        WM_DISPLAYCHANGE => {
            NEEDS_REATTACH.store(true, Ordering::Relaxed);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn create_monitor_canvases(app_cfg: &AppConfig, windowed: bool) -> Vec<MonitorCanvas> {
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("WallpaperEngineRustGdi");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        if windowed {
            let hwnd = CreateWindowExW(
                Default::default(),
                class_name,
                w!("WallpaperEngineRust (Preview)"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1280,
                720,
                None,
                None,
                hinstance,
                None,
            )
            .expect("CreateWindowExW preview failed");
            return vec![MonitorCanvas {
                hwnd,
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
                backbuffer: GdiBackbuffer::new(hwnd, 1280, 720),
            }];
        }

        let monitors = win32::monitor::enumerate_monitors();
        let targets: Vec<(i32, i32, i32, i32)> = match app_cfg.monitor_mode {
            MonitorMode::Span => {
                let min_x = monitors.iter().map(|m| m.x).min().unwrap_or(0);
                let min_y = monitors.iter().map(|m| m.y).min().unwrap_or(0);
                let max_x = monitors.iter().map(|m| m.x + m.width).max().unwrap_or(1920);
                let max_y = monitors.iter().map(|m| m.y + m.height).max().unwrap_or(1080);
                vec![(min_x, min_y, max_x - min_x, max_y - min_y)]
            }
            MonitorMode::PerMonitor | MonitorMode::Clone => monitors
                .iter()
                .map(|m| (m.x, m.y, m.width, m.height))
                .collect(),
        };

        let mut canvases = Vec::new();
        for (x, y, w, h) in targets {
            if let Ok(hwnd) = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class_name,
                w!("WallpaperEngineRust"),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                w,
                h,
                None,
                None,
                hinstance,
                None,
            ) {
                let _ = win32::workerw::attach_to_desktop(hwnd, x, y, w, h);
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                canvases.push(MonitorCanvas {
                    hwnd,
                    x,
                    y,
                    width: w,
                    height: h,
                    backbuffer: GdiBackbuffer::new(hwnd, w, h),
                });
            }
        }
        canvases
    }
}

fn is_desktop_or_preview_focused(windowed: bool) -> bool {
    if windowed {
        return true;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return true;
        }
        let mut buf = [0u16; 64];
        let len = GetClassNameW(fg, &mut buf) as usize;
        let cls = String::from_utf16_lossy(&buf[..len]);
        cls == "Progman" || cls == "WorkerW"
    }
}

fn update_eyes_drag(
    canvases: &[MonitorCanvas],
    theme: &mut ThemeConfig,
    drag: &mut EyesDragState,
    prev_down: &mut bool,
    windowed: bool,
) {
    unsafe {
        let is_down = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
        let alt_down = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
        let mut cursor = POINT::default();
        if GetCursorPos(&mut cursor).is_err() {
            *prev_down = is_down;
            return;
        }

        let Some(eyes) = theme.widgets.iter_mut().find(|w| w.id == "eyes" && w.visible) else {
            drag.active = false;
            *prev_down = is_down;
            return;
        };

        if is_down && !*prev_down && is_desktop_or_preview_focused(windowed) {
            for (idx, c) in canvases.iter().enumerate() {
                if cursor.x >= c.x
                    && cursor.x < c.x + c.width
                    && cursor.y >= c.y
                    && cursor.y < c.y + c.height
                {
                    let ex = c.x + (eyes.rect.x * c.width as f32).round() as i32;
                    let ey = c.y + (eyes.rect.y * c.height as f32).round() as i32;
                    let ew = (eyes.rect.w * c.width as f32).round() as i32;
                    let eh = (eyes.rect.h * c.height as f32).round() as i32;
                    let in_titlebar =
                        cursor.x >= ex && cursor.x <= ex + ew && cursor.y >= ey && cursor.y <= ey + 24;
                    let in_body =
                        cursor.x >= ex && cursor.x <= ex + ew && cursor.y >= ey && cursor.y <= ey + eh;

                    if in_titlebar || (alt_down && in_body) {
                        drag.active = true;
                        drag.monitor_idx = idx;
                        drag.start_cursor = cursor;
                        drag.start_rect_x = eyes.rect.x;
                        drag.start_rect_y = eyes.rect.y;
                        break;
                    }
                }
            }
        } else if is_down && drag.active {
            if let Some(c) = canvases.get(drag.monitor_idx) {
                let dx = (cursor.x - drag.start_cursor.x) as f32 / c.width as f32;
                let dy = (cursor.y - drag.start_cursor.y) as f32 / c.height as f32;
                eyes.rect.x = (drag.start_rect_x + dx).clamp(0.0, (1.0 - eyes.rect.w).max(0.0));
                eyes.rect.y = (drag.start_rect_y + dy).clamp(0.0, (1.0 - eyes.rect.h).max(0.0));
            }
        } else if !is_down && drag.active {
            drag.active = false;
            let _ = theme.save(&theme_path(&theme.name));
        }

        *prev_down = is_down;
    }
}

fn resolve_working_dir() {
    if PathBuf::from("assets").exists() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..4 {
            if let Some(d) = dir {
                if d.join("assets").exists() {
                    let _ = std::env::set_current_dir(d);
                    return;
                }
                dir = d.parent();
            }
        }
    }
}

fn main() {
    env_logger::init();
    resolve_working_dir();
    let _ = std::fs::remove_file("wallpaper-debug.log");
    win32::workerw::debug_log("Starting wallpaper-engine-rust");
    ensure_default_cyberpunk_assets();

    let windowed = std::env::args().any(|a| a == "--windowed");
    let cfg_path = PathBuf::from("config.toml");
    let mut app_cfg = AppConfig::load_or_default(&cfg_path);
    let _ = app_cfg.save(&cfg_path);
    if !windowed && app_cfg.auto_start {
        let _ = win32::autostart::set_autostart(true);
    }
    let mut theme = ThemeConfig::load_or_create(&theme_path(&app_cfg.active_theme));

    let tray = AppTray::create(win32::autostart::is_autostart_enabled()).ok();
    let mut canvases = create_monitor_canvases(&app_cfg, windowed);
    unsafe {
        for c in &canvases {
            SetWindowLongPtrW(c.hwnd, GWLP_USERDATA, (&c.backbuffer as *const GdiBackbuffer) as isize);
        }
    }
    let mut providers = SharedProviders::new();

    let mut paused = false;
    let mut fullscreen_paused = false;
    let mut rendered_first = false;
    let mut last_fs_check = Instant::now() - Duration::from_secs(5);
    let mut last_health_check = Instant::now();
    let mut last_loop_tick = Instant::now();
    let mut pending_reattach_at: Option<Instant> = None;
    let mut last_frame = Instant::now() - Duration::from_secs(1);
    let mut prev_lbutton = false;
    let mut drag = EyesDragState {
        active: false,
        monitor_idx: 0,
        start_cursor: POINT::default(),
        start_rect_x: 0.0,
        start_rect_y: 0.0,
    };

    unsafe {
        let mut msg = MSG::default();
        'main_loop: loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    break 'main_loop;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Some(t) = &tray {
                if let Some(action) = t.poll_action() {
                    match action {
                        TrayAction::TogglePause => paused = !paused,
                        TrayAction::ToggleAutoStart => {
                            app_cfg.auto_start = !app_cfg.auto_start;
                            let _ = win32::autostart::set_autostart(app_cfg.auto_start);
                            let _ = app_cfg.save(&cfg_path);
                            t.set_autostart_checked(app_cfg.auto_start);
                        }
                        TrayAction::ReloadTheme => {
                            app_cfg = AppConfig::load_or_default(&cfg_path);
                            theme = ThemeConfig::load_or_create(&theme_path(&app_cfg.active_theme));
                            providers.clear_media_cache();
                            NEEDS_REATTACH.store(true, Ordering::Relaxed);
                        }
                        TrayAction::Exit => break 'main_loop,
                    }
                }
            }

            let now = Instant::now();

            // Detect sleep/wake via wall-clock gap (>4s) since WS_CHILD windows don't receive WM_POWERBROADCAST
            if now.duration_since(last_loop_tick) > Duration::from_secs(4) {
                win32::workerw::debug_log("Detected sleep/wake time jump, scheduling re-attach");
                pending_reattach_at = Some(now + Duration::from_millis(1500));
            }
            last_loop_tick = now;

            // Periodic health check in case Explorer/Progman restarted
            if !windowed && now.duration_since(last_health_check) >= Duration::from_secs(3) {
                last_health_check = now;
                let broken = canvases.iter().any(|c| {
                    GetParent(c.hwnd).is_err() || !IsWindowVisible(c.hwnd).as_bool()
                });
                if broken {
                    NEEDS_REATTACH.store(true, Ordering::Relaxed);
                }
            }

            if pending_reattach_at.is_some_and(|t| now >= t) {
                pending_reattach_at = None;
                NEEDS_REATTACH.store(true, Ordering::Relaxed);
            }

            if NEEDS_REATTACH.swap(false, Ordering::Relaxed) {
                if !windowed {
                    for c in &mut canvases {
                        let _ = win32::workerw::attach_to_desktop(c.hwnd, c.x, c.y, c.width, c.height);
                        c.backbuffer.reset_swapchain(c.hwnd);
                    }
                }
                rendered_first = false;
                win32::workerw::debug_log("Re-attached and reset swapchain");
            }
            if !windowed
                && app_cfg.auto_pause_fullscreen
                && now.duration_since(last_fs_check) >= Duration::from_millis(500)
            {
                last_fs_check = now;
                fullscreen_paused = win32::fullscreen::is_fullscreen_app_active();
            }

            if !paused && !fullscreen_paused {
                update_eyes_drag(&canvases, &mut theme, &mut drag, &mut prev_lbutton, windowed);
            }

            let fps = app_cfg.target_fps.max(5) as u64;
            let frame_dur = Duration::from_millis(1000 / fps);
            if (!rendered_first || (!paused && !fullscreen_paused))
                && now.duration_since(last_frame) >= frame_dur
            {
                last_frame = now;
                providers.update(now);
                let mut present_failed = false;
                for c in &canvases {
                    if !c.backbuffer.render_and_blit(c.hwnd, &theme, &mut providers, now) {
                        present_failed = true;
                    }
                }
                if present_failed {
                    NEEDS_REATTACH.store(true, Ordering::Relaxed);
                }
                if !rendered_first {
                    rendered_first = true;
                    win32::workerw::debug_log(&format!(
                        "Rendered first frame (canvases={}, fullscreen_paused={})",
                        canvases.len(),
                        fullscreen_paused
                    ));
                }
            }

            std::thread::sleep(Duration::from_millis(8));
        }
    }
}
