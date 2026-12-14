use std::fs::OpenOptions;
use std::io::Write;
use windows::core::w;
use windows::Win32::Foundation::{BOOL, GetLastError, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetWindowLongW, GetWindowRect, IsWindowVisible,
    SendMessageTimeoutW, SetParent, SetWindowLongW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
    GWL_STYLE, HWND_TOP, SMTO_NORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WS_CAPTION, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP, WS_THICKFRAME, WS_VISIBLE,
};

pub fn debug_log(msg: &str) {
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open("wallpaper-debug.log")
    {
        let _ = writeln!(f, "{}", msg);
    }
}

unsafe fn describe_hwnd(label: &str, h: HWND) -> String {
    let mut r = RECT::default();
    let _ = GetWindowRect(h, &mut r);
    let vis = IsWindowVisible(h).as_bool();
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    format!(
        "{}={:?}(vis={},rect=[{},{},{},{}],ex=0x{:x})",
        label, h.0, vis, r.left, r.top, r.right, r.bottom, ex
    )
}

enum AttachTarget {
    ProgmanBehindShell { progman: HWND, shell_view: HWND },
    TopWorkerW(HWND),
}

fn find_attach_target() -> Option<AttachTarget> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), None).ok()?;
        let mut _result: usize = 0;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0xD),
            LPARAM(0x1),
            SMTO_NORMAL,
            1000,
            Some(&mut _result),
        );

        // Win11 24H2+: SHELLDLL_DefView + WorkerW are children of Progman
        if let Ok(shell_view) = FindWindowExW(progman, HWND::default(), w!("SHELLDLL_DefView"), None) {
            if !shell_view.0.is_null() {
                if let Ok(child_worker) = FindWindowExW(progman, HWND::default(), w!("WorkerW"), None) {
                    if !child_worker.0.is_null() {
                        debug_log(&format!(
                            "Win11 24H2+: {} | {} | {}",
                            describe_hwnd("Progman", progman),
                            describe_hwnd("ShellView", shell_view),
                            describe_hwnd("ChildWorkerW", child_worker),
                        ));
                        return Some(AttachTarget::ProgmanBehindShell {
                            progman,
                            shell_view,
                        });
                    }
                }
            }
        }

        // Classic Win10/Win11 <=23H2
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0),
            LPARAM(0),
            SMTO_NORMAL,
            1000,
            Some(&mut _result),
        );
        let mut worker_w = HWND::default();
        let ptr = &mut worker_w as *mut HWND;
        let _ = EnumWindows(Some(enum_windows_proc), LPARAM(ptr as isize));

        if !worker_w.0.is_null() {
            debug_log(&format!("Classic {}", describe_hwnd("TopWorkerW", worker_w)));
            return Some(AttachTarget::TopWorkerW(worker_w));
        }

        debug_log("find_attach_target: NONE found");
        None
    }
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam.0 as *mut HWND);
    if let Ok(shell_view) = FindWindowExW(hwnd, HWND::default(), w!("SHELLDLL_DefView"), None) {
        if !shell_view.0.is_null() {
            if let Ok(worker) = FindWindowExW(HWND::default(), hwnd, w!("WorkerW"), None) {
                if !worker.0.is_null() {
                    *out = worker;
                    return BOOL(0);
                }
            }
        }
    }
    BOOL(1)
}

pub fn attach_to_desktop(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) -> bool {
    let Some(target) = find_attach_target() else {
        debug_log("attach_to_desktop: no target");
        return false;
    };

    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let new_style =
            (style & !(WS_POPUP.0 | WS_CAPTION.0 | WS_THICKFRAME.0)) | WS_CHILD.0 | WS_VISIBLE.0;
        SetWindowLongW(hwnd, GWL_STYLE, new_style as i32);

        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            (ex_style | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as i32,
        );

        let (parent, insert_after, flags) = match target {
            AttachTarget::TopWorkerW(worker_w) => (
                worker_w,
                HWND_TOP,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            ),
            AttachTarget::ProgmanBehindShell {
                progman,
                shell_view,
            } => (
                progman,
                shell_view,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            ),
        };

        let sp_res = SetParent(hwnd, parent);

        let mut parent_rect = RECT::default();
        let (local_x, local_y) = if GetWindowRect(parent, &mut parent_rect).is_ok() {
            (x - parent_rect.left, y - parent_rect.top)
        } else {
            (x, y)
        };

        let swp_ok = SetWindowPos(hwnd, insert_after, local_x, local_y, width, height, flags).is_ok();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        debug_log(&format!(
            "attach_to_desktop: {} sp={} swp={} err={:?}",
            describe_hwnd("Self", hwnd),
            sp_res.is_ok(),
            swp_ok,
            GetLastError()
        ));
        swp_ok
    }
}
