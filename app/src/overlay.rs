//! 铺满整块屏的透明窗口，到期提醒和看图共用
//! 每种窗口只建一次，收起时藏起来并让点击穿过去：反复销毁重建 WebView2 会卡，也不能留一块看不见的挡板

use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[cfg(target_os = "windows")]
use crate::hotkey;

/// 建出来先藏着。Windows 上要在后台线程里叫，主线程或 IPC 回调里建会卡死；macOS 要在主线程上叫
pub fn build(app: &tauri::AppHandle, label: &str, page: &str, title: &str) -> tauri::Result<WebviewWindow> {
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title(title)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false);
    #[cfg(target_os = "macos")]
    return crate::screen::build_floating(app, || builder.build());
    #[cfg(not(target_os = "macos"))]
    return builder.build();
}

/// 铺到 `ref_hwnd` 所在的那块屏上，显示出来并拿到键盘焦点；在主线程上叫
pub fn present(app: &tauri::AppHandle, win: &WebviewWindow, ref_hwnd: isize) {
    let _ = win.set_ignore_cursor_events(false);
    let rect = place(app, win, ref_hwnd);
    let _ = win.show();
    let _ = win.unminimize();
    #[cfg(target_os = "windows")]
    if let Some(h) = hwnd(win) {
        win32_show_topmost(h, rect);
        configure_win32(win);
        hotkey::force_foreground_hwnd(h);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = rect;
    let _ = win.set_focus();
}

/// 藏起来留着下次用：先让点击穿过去再藏
pub fn hide(win: &WebviewWindow) {
    let _ = win.set_ignore_cursor_events(true);
    configure_win32(win);
    #[cfg(target_os = "windows")]
    if let Some(h) = hwnd(win) {
        win32_hide_window(h);
    }
    let _ = win.hide();
}

pub fn hwnd(win: &WebviewWindow) -> Option<isize> {
    #[cfg(target_os = "windows")]
    {
        win.hwnd().ok().map(|h| h.0 as isize)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = win;
        None
    }
}

/// 获取当前用户正在工作所在的显示器物理矩形 (x, y, width, height)
#[cfg(target_os = "windows")]
fn active_monitor_rect(app: &tauri::AppHandle, ref_hwnd: isize) -> Option<(i32, i32, u32, u32)> {
    #[repr(C)]
    #[derive(Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MONITORINFO {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MONITORINFO) -> i32;
    }

    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;

    unsafe {
        let mut hmon = if ref_hwnd != 0 {
            MonitorFromWindow(ref_hwnd, MONITOR_DEFAULTTONEAREST)
        } else {
            0
        };
        if hmon == 0 {
            hmon = MonitorFromWindow(0, MONITOR_DEFAULTTOPRIMARY);
        }
        if hmon != 0 {
            let mut info = MONITORINFO {
                cb_size: std::mem::size_of::<MONITORINFO>() as u32,
                rc_monitor: RECT::default(),
                rc_work: RECT::default(),
                dw_flags: 0,
            };
            if GetMonitorInfoW(hmon, &mut info) != 0 {
                let r = info.rc_monitor;
                let w = (r.right - r.left).max(640) as u32;
                // 高度少 1 物理像素避免 Windows DWM 触发独占全屏优化，确保 WebView2 100% 透明叠层
                let h = (r.bottom - r.top - 1).max(480) as u32;
                return Some((r.left, r.top, w, h));
            }
        }
    }

    fallback_tauri_monitor_rect(app)
}

#[cfg(not(target_os = "windows"))]
fn active_monitor_rect(app: &tauri::AppHandle, _ref_hwnd: isize) -> Option<(i32, i32, u32, u32)> {
    fallback_tauri_monitor_rect(app)
}

fn fallback_tauri_monitor_rect(app: &tauri::AppHandle) -> Option<(i32, i32, u32, u32)> {
    let mon = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let pos = mon.position();
    let size = mon.size();
    #[cfg(target_os = "windows")]
    let h = size.height.saturating_sub(1).max(480);
    #[cfg(not(target_os = "windows"))]
    let h = size.height.max(480);
    Some((pos.x, pos.y, size.width.max(640), h))
}

#[cfg(target_os = "windows")]
fn configure_win32(win: &WebviewWindow) {
    use std::ffi::c_void;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        #[cfg(target_pointer_width = "64")]
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        #[cfg(target_pointer_width = "64")]
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        #[cfg(target_pointer_width = "32")]
        fn GetWindowLongW(hwnd: isize, n_index: i32) -> i32;
        #[cfg(target_pointer_width = "32")]
        fn SetWindowLongW(hwnd: isize, n_index: i32, dw_new_long: isize) -> i32;
    }

    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    let _ = win.set_skip_taskbar(true);
    if let Ok(hwnd) = win.hwnd() {
        let h = hwnd.0 as isize;
        unsafe {
            // 禁用 Windows 11 窗口圆角裁切，让画面贴满屏幕四角
            let no_round: u32 = 1; // DWMWCP_DONOTROUND
            let _ = DwmSetWindowAttribute(
                h,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &no_round as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            // 强制工具窗样式，不闪现任务栏页签或 Alt+Tab 残留
            #[cfg(target_pointer_width = "64")]
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            #[cfg(target_pointer_width = "32")]
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as isize;

            let next = (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
            if next != ex {
                #[cfg(target_pointer_width = "64")]
                let _ = SetWindowLongPtrW(h, GWL_EXSTYLE, next);
                #[cfg(target_pointer_width = "32")]
                let _ = SetWindowLongW(h, GWL_EXSTYLE, next as i32);

                let _ = SetWindowPos(
                    h,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn win32_show_topmost(hwnd: isize, rect: (i32, i32, u32, u32)) {
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
    }
    const SW_SHOW: i32 = 5;
    const HWND_TOPMOST: isize = -1;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.0,
            rect.1,
            rect.2 as i32,
            rect.3 as i32,
            SWP_SHOWWINDOW,
        );
    }
}

#[cfg(target_os = "windows")]
fn win32_hide_window(hwnd: isize) {
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    }
    const SW_HIDE: i32 = 0;
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

#[cfg(not(target_os = "windows"))]
fn configure_win32(_win: &WebviewWindow) {}

/// 铺满用户正在用的那块屏，返回最终使用的物理矩形（Windows 供 SetWindowPos 同步使用）
fn place(app: &tauri::AppHandle, win: &WebviewWindow, prev_hwnd: isize) -> (i32, i32, u32, u32) {
    #[cfg(target_os = "macos")]
    if crate::screen::cover(win) {
        return (0, 0, 0, 0);
    }
    let rect = active_monitor_rect(app, prev_hwnd).unwrap_or((0, 0, 1920, 1079));
    let _ = win.set_position(PhysicalPosition::new(rect.0, rect.1));
    let _ = win.set_size(PhysicalSize::new(rect.2, rect.3));
    configure_win32(win);
    rect
}
