//! 到期未完成的全屏提醒
//! - 后台轻量化定时巡检到期任务（按 `(item_id, due_at)` 去重，绝不重复轰炸；修改或延后截止时间后重新生效）
//! - 启动时对早于今天的跨天历史遗留任务静默登记，避免每次重启误弹窗
//! - 在用户当前正在工作的显示器上弹出透明无边框的全屏提醒（支持一键完成 / 延后 / 打开 / Esc 回退原窗口）

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use chrono::{Local, NaiveDateTime};
use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::hotkey;
use crate::models::{AlertPayload, AlertTaskItem, TodoItem};

pub const ALERT_WINDOW_LABEL: &str = "alert-overlay";

#[derive(Default)]
pub struct AlertRuntime {
    /// 已触发/确认过的任务截止时间映射：item_id -> due_at
    pub triggered: HashMap<String, String>,
    /// 当前浮窗展示中的警告载荷（None 表示应当隐藏）
    pub current_payload: Option<AlertPayload>,
    /// 弹出全屏警告前的前台窗口句柄（用于消除后无缝恢复焦点）
    pub prev_hwnd: isize,
    /// 自增代次，避免异步创建期间已被关闭却在回调里误显示旧提醒
    pub generation: u64,
}

pub struct ManagedAlert {
    pub runtime: Mutex<AlertRuntime>,
    /// 防止并发重复创建 `alert-overlay` 窗口
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub creating: AtomicBool,
}

impl ManagedAlert {
    pub fn new(initial_items: &[TodoItem]) -> Self {
        let mut rt = AlertRuntime::default();
        let today = Local::now().format("%Y-%m-%d").to_string();
        for item in initial_items {
            if !item.done && !item.due_at.is_empty() {
                let due_date = item.due_at.split('T').next().unwrap_or("");
                if !due_date.is_empty() && due_date < today.as_str() {
                    rt.triggered.insert(item.id.clone(), item.due_at.clone());
                }
            }
        }
        Self {
            runtime: Mutex::new(rt),
            creating: AtomicBool::new(false),
        }
    }
}

pub fn parse_due_local(due_at: &str) -> Option<NaiveDateTime> {
    let trimmed = due_at.trim();
    if trimmed.is_empty() {
        return None;
    }
    NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S"))
        .ok()
}

/// 找出所有已到期未完成、且尚未针对当前 `due_at` 弹窗过的任务
pub fn collect_newly_overdue(
    items: &[TodoItem],
    now: NaiveDateTime,
    triggered: &mut HashMap<String, String>,
) -> Vec<AlertTaskItem> {
    // 清理已完成或已被修改截止时间的旧记录，确保重新打开/延后后还能提醒
    let active_due: HashMap<&str, &str> = items
        .iter()
        .filter(|i| !i.done && !i.due_at.is_empty())
        .map(|i| (i.id.as_str(), i.due_at.as_str()))
        .collect();
    triggered.retain(|id, due| active_due.get(id.as_str()).copied() == Some(due.as_str()));

    let mut overdue: Vec<AlertTaskItem> = Vec::new();
    for item in items {
        if item.done || item.due_at.is_empty() {
            continue;
        }
        if triggered.get(&item.id).map(|s| s.as_str()) == Some(item.due_at.as_str()) {
            continue;
        }
        if let Some(due_dt) = parse_due_local(&item.due_at) {
            if due_dt <= now {
                overdue.push(AlertTaskItem {
                    id: item.id.clone(),
                    text: item.text.clone(),
                    due_at: item.due_at.clone(),
                    notes: item.notes.clone(),
                    important: item.important,
                });
            }
        }
    }

    // 按截止时间先后排序（重要条目优先）
    overdue.sort_by(|a, b| {
        b.important
            .cmp(&a.important)
            .then_with(|| a.due_at.cmp(&b.due_at))
    });
    overdue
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
fn configure_overlay_win32(win: &WebviewWindow) {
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
            // 禁用 Windows 11 窗口圆角裁切，让全屏边缘警戒框完整贴合屏幕四角
            let no_round: u32 = 1; // DWMWCP_DONOTROUND
            let _ = DwmSetWindowAttribute(
                h,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &no_round as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            // 全屏提醒也强制工具窗样式，不闪现任务栏页签或 Alt+Tab 残留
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
fn configure_overlay_win32(_win: &WebviewWindow) {}

/// 把提醒铺满用户正在用的那块屏，返回最终使用的物理矩形（Windows 供 SetWindowPos 同步使用）
fn place_overlay(app: &tauri::AppHandle, win: &WebviewWindow, prev_hwnd: isize) -> (i32, i32, u32, u32) {
    #[cfg(target_os = "macos")]
    if crate::screen::cover(win) {
        return (0, 0, 0, 0);
    }
    let rect = active_monitor_rect(app, prev_hwnd).unwrap_or((0, 0, 1920, 1079));
    let _ = win.set_position(PhysicalPosition::new(rect.0, rect.1));
    let _ = win.set_size(PhysicalSize::new(rect.2, rect.3));
    configure_overlay_win32(win);
    rect
}

/// 隐藏并复用全屏提醒窗（先设为点击穿透再隐藏，绝不销毁 WebView2 也绝不留透明挡板）
fn hide_overlay_window(win: &WebviewWindow) {
    let _ = win.set_ignore_cursor_events(true);
    configure_overlay_win32(win);
    #[cfg(target_os = "windows")]
    if let Some(h) = get_win_hwnd(win) {
        win32_hide_window(h);
    }
    let _ = win.hide();
    let _ = win.eval("window.__todotAlertDormant && window.__todotAlertDormant();");
}

/// 在主线程上把已就绪的全屏提醒窗显示出来并拉到最前
fn present_overlay_on_main(app: &tauri::AppHandle, win: &WebviewWindow, prev_hwnd: isize, eval_show: bool) {
    let _ = win.set_ignore_cursor_events(false);
    let rect = place_overlay(app, win, prev_hwnd);
    let _ = win.show();
    let _ = win.unminimize();
    #[cfg(target_os = "windows")]
    if let Some(h) = get_win_hwnd(win) {
        win32_show_topmost(h, rect);
        configure_overlay_win32(win);
        hotkey::force_foreground_hwnd(h);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = rect;
    let _ = win.set_focus();
    if eval_show {
        let _ = win.eval("window.__todotShowAlert && window.__todotShowAlert();");
    }
}

/// 把全屏提醒窗的显示派发出去（Windows 上绝不在主线程或 WebView2 IPC 回调里同步 build 新窗口，避免 COM 重入卡死）
pub fn show_alert_overlay(app: &tauri::AppHandle, payload: AlertPayload) {
    let prev_hwnd = hotkey::get_foreground_hwnd();
    let overlay_hwnd = app
        .get_webview_window(ALERT_WINDOW_LABEL)
        .and_then(|w| get_win_hwnd(&w))
        .unwrap_or(0);

    let (my_gen, saved_prev) = if let Some(alert_state) = app.try_state::<ManagedAlert>() {
        if let Ok(mut rt) = alert_state.runtime.lock() {
            if !payload.preview {
                for item in &payload.items {
                    rt.triggered.insert(item.id.clone(), item.due_at.clone());
                }
            }
            if prev_hwnd != 0 && prev_hwnd != overlay_hwnd {
                rt.prev_hwnd = prev_hwnd;
            }
            rt.current_payload = Some(payload);
            rt.generation = rt.generation.wrapping_add(1);
            (rt.generation, rt.prev_hwnd)
        } else {
            return;
        }
    } else {
        return;
    };

    if app.get_webview_window(ALERT_WINDOW_LABEL).is_some() {
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let should_show = app_handle
                .try_state::<ManagedAlert>()
                .and_then(|s| {
                    s.runtime
                        .lock()
                        .ok()
                        .map(|rt| rt.generation == my_gen && rt.current_payload.is_some())
                })
                .unwrap_or(false);
            if !should_show {
                return;
            }
            if let Some(existing) = app_handle.get_webview_window(ALERT_WINDOW_LABEL) {
                present_overlay_on_main(&app_handle, &existing, saved_prev, true);
            }
        });
        return;
    }

    #[cfg(target_os = "windows")]
    {
        use std::sync::atomic::Ordering;
        let Some(alert_state) = app.try_state::<ManagedAlert>() else {
            return;
        };
        if alert_state.creating.swap(true, Ordering::SeqCst) {
            return;
        }
        let app_bg = app.clone();
        std::thread::spawn(move || {
            let built = WebviewWindowBuilder::new(
                &app_bg,
                ALERT_WINDOW_LABEL,
                WebviewUrl::App("alert.html".into()),
            )
            .title("TODOT 到期提醒")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false)
            .build();

            let app_main = app_bg.clone();
            match built {
                Ok(win) => {
                    let _ = app_bg.run_on_main_thread(move || {
                        let (active, ref_hwnd) = app_main
                            .try_state::<ManagedAlert>()
                            .map(|s| {
                                s.creating.store(false, Ordering::SeqCst);
                                s.runtime
                                    .lock()
                                    .ok()
                                    .map(|rt| (rt.current_payload.is_some(), rt.prev_hwnd))
                                    .unwrap_or((false, 0))
                            })
                            .unwrap_or((false, 0));

                        if active {
                            present_overlay_on_main(&app_main, &win, ref_hwnd, true);
                        } else {
                            hide_overlay_window(&win);
                        }
                    });
                }
                Err(_) => {
                    if let Some(s) = app_bg.try_state::<ManagedAlert>() {
                        s.creating.store(false, Ordering::SeqCst);
                    }
                }
            }
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let active = app_handle
                .try_state::<ManagedAlert>()
                .and_then(|s| s.runtime.lock().ok().map(|rt| rt.current_payload.is_some()))
                .unwrap_or(false);
            if !active {
                return;
            }
            if let Some(existing) = app_handle.get_webview_window(ALERT_WINDOW_LABEL) {
                present_overlay_on_main(&app_handle, &existing, saved_prev, true);
                return;
            }

            let builder = WebviewWindowBuilder::new(
                &app_handle,
                ALERT_WINDOW_LABEL,
                WebviewUrl::App("alert.html".into()),
            )
            .title("TODOT 到期提醒")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false);

            #[cfg(target_os = "macos")]
            let built = crate::screen::build_floating(&app_handle, || builder.build());
            #[cfg(not(target_os = "macos"))]
            let built = builder.build();

            if let Ok(win) = built {
                present_overlay_on_main(&app_handle, &win, saved_prev, false);
            }
        });
    }
}

pub fn close_alert_overlay(app: &tauri::AppHandle, restore_prev_focus: bool) {
    let prev_hwnd = if let Some(alert_state) = app.try_state::<ManagedAlert>() {
        if let Ok(mut rt) = alert_state.runtime.lock() {
            if let Some(payload) = rt.current_payload.take() {
                if !payload.preview {
                    for it in payload.items {
                        rt.triggered.insert(it.id, it.due_at);
                    }
                }
            }
            rt.generation = rt.generation.wrapping_add(1);
            let h = rt.prev_hwnd;
            rt.prev_hwnd = 0;
            h
        } else {
            0
        }
    } else {
        0
    };

    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mut overlay_hwnd = 0isize;
        if let Some(win) = app_handle.get_webview_window(ALERT_WINDOW_LABEL) {
            overlay_hwnd = get_win_hwnd(&win).unwrap_or(0);
            hide_overlay_window(&win);
        }

        if restore_prev_focus && prev_hwnd != 0 {
            let main_hwnd = app_handle
                .get_webview_window("main")
                .and_then(|w| get_win_hwnd(&w))
                .unwrap_or(0);
            if main_hwnd != 0 && prev_hwnd == main_hwnd {
                if let Some(main_win) = app_handle.get_webview_window("main") {
                    crate::show_main_focused(&main_win);
                }
            } else {
                hotkey::restore_foreground_hwnd(prev_hwnd, overlay_hwnd);
            }
        }
    });
}

fn get_win_hwnd(win: &WebviewWindow) -> Option<isize> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(id: &str, due_at: &str, done: bool) -> TodoItem {
        TodoItem {
            id: id.to_string(),
            text: format!("Task {}", id),
            notes: String::new(),
            created_at: "2026-12-25T09:00".to_string(),
            created_date: "2026-12-25".to_string(),
            due_at: due_at.to_string(),
            completed_at: String::new(),
            completed_date: String::new(),
            deleted_at: String::new(),
            images: Vec::new(),
            files: Vec::new(),
            done,
            important: false,
            order: 0,
            recurrence: String::new(),
            recurrence_spawned_id: String::new(),
        }
    }

    #[test]
    fn triggers_once_for_due_item_and_retriggers_after_snooze() {
        let now = NaiveDateTime::parse_from_str("2026-12-25T14:00", "%Y-%m-%dT%H:%M").unwrap();
        let mut triggered = HashMap::new();

        let items = vec![
            sample_item("a", "2026-12-25T14:00", false),
            sample_item("b", "2026-12-25T15:00", false),
            sample_item("c", "2026-12-25T13:00", true),
        ];

        let first = collect_newly_overdue(&items, now, &mut triggered);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].id, "a");

        // 标记已触发后不再重复报警
        triggered.insert("a".to_string(), "2026-12-25T14:00".to_string());
        let second = collect_newly_overdue(&items, now, &mut triggered);
        assert!(second.is_empty());

        // 延后至 14:15 后，到 14:15 会再次触发
        let snoozed_items = vec![sample_item("a", "2026-12-25T14:15", false)];
        let later = NaiveDateTime::parse_from_str("2026-12-25T14:15", "%Y-%m-%dT%H:%M").unwrap();
        let third = collect_newly_overdue(&snoozed_items, later, &mut triggered);
        assert_eq!(third.len(), 1);
        assert_eq!(third[0].due_at, "2026-12-25T14:15");
    }

    #[test]
    fn managed_alert_starts_clean_and_ready_for_reuse() {
        let mgr = ManagedAlert::new(&[sample_item("past", "2020-01-01T10:00", false)]);
        let rt = mgr.runtime.lock().unwrap();
        assert!(rt.current_payload.is_none());
        assert_eq!(rt.generation, 0);
        assert_eq!(rt.prev_hwnd, 0);
        assert!(rt.triggered.contains_key("past"));
    }
}
