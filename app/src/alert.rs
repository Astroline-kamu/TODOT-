//! 到期未完成的全屏提醒
//! - 后台轻量化定时巡检到期任务（按 `(item_id, due_at)` 去重，绝不重复轰炸；修改或延后截止时间后重新生效）
//! - 启动时对早于今天的跨天历史遗留任务静默登记，避免每次重启误弹窗
//! - 在用户当前正在工作的显示器上弹出透明无边框的全屏提醒（支持一键完成 / 延后 / 打开 / Esc 回退原窗口）

use std::collections::HashMap;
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
    /// 当前浮窗展示中的警告载荷
    pub current_payload: Option<AlertPayload>,
    /// 弹出全屏警告前的前台窗口句柄（用于消除后无缝恢复焦点）
    pub prev_hwnd: isize,
}

pub struct ManagedAlert {
    pub runtime: Mutex<AlertRuntime>,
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

    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            // 禁用 Windows 11 窗口圆角裁切，让全屏边缘警戒框完整贴合屏幕四角
            let no_round: u32 = 1; // DWMWCP_DONOTROUND
            let _ = DwmSetWindowAttribute(
                hwnd.0 as isize,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &no_round as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn configure_overlay_win32(_win: &WebviewWindow) {}

/// macOS：铺满键盘焦点所在的那块屏，并抬到菜单栏和程序坞上面。
/// 直接用系统坐标，不经过物理像素换算：几块屏缩放不同时，按窗口原来那块屏的比例换算会落错地方。
#[cfg(target_os = "macos")]
fn cover_active_screen(win: &WebviewWindow) -> bool {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSPopUpMenuWindowLevel, NSScreen, NSWindow, NSWindowCollectionBehavior,
    };

    let Some(screen) = MainThreadMarker::new().and_then(NSScreen::mainScreen) else {
        return false;
    };
    let Ok(ptr) = win.ns_window() else {
        return false;
    };
    if ptr.is_null() {
        return false;
    }
    // SAFETY: 指针来自仍然存活的 Tauri 窗口，且上面已确认身处主线程
    let ns_window = unsafe { &*(ptr as *const NSWindow) };
    ns_window.setLevel(NSPopUpMenuWindowLevel);
    ns_window.setCollectionBehavior(
        ns_window.collectionBehavior()
            | NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    ns_window.setFrame_display(screen.frame(), true);
    true
}

/// 把提醒铺满用户正在用的那块屏
fn place_overlay(app: &tauri::AppHandle, win: &WebviewWindow, prev_hwnd: isize) {
    #[cfg(target_os = "macos")]
    if cover_active_screen(win) {
        return;
    }
    let rect = active_monitor_rect(app, prev_hwnd).unwrap_or((0, 0, 1920, 1079));
    let _ = win.set_position(PhysicalPosition::new(rect.0, rect.1));
    let _ = win.set_size(PhysicalSize::new(rect.2, rect.3));
    configure_overlay_win32(win);
}

/// 在主线程上弹出（或刷新）全屏提醒
pub fn show_alert_overlay(app: &tauri::AppHandle, payload: AlertPayload) {
    let prev_hwnd = hotkey::get_foreground_hwnd();
    let app_handle = app.clone();

    let _ = app.run_on_main_thread(move || {
        if let Some(alert_state) = app_handle.try_state::<ManagedAlert>() {
            if let Ok(mut rt) = alert_state.runtime.lock() {
                if !payload.preview {
                    for item in &payload.items {
                        rt.triggered.insert(item.id.clone(), item.due_at.clone());
                    }
                }
                let overlay_hwnd = app_handle
                    .get_webview_window(ALERT_WINDOW_LABEL)
                    .and_then(|w| get_win_hwnd(&w))
                    .unwrap_or(0);
                if prev_hwnd != 0 && prev_hwnd != overlay_hwnd {
                    rt.prev_hwnd = prev_hwnd;
                }
                rt.current_payload = Some(payload);
            }
        }

        if let Some(existing) = app_handle.get_webview_window(ALERT_WINDOW_LABEL) {
            place_overlay(&app_handle, &existing, prev_hwnd);
            let _ = existing.show();
            let _ = existing.unminimize();
            if let Some(h) = get_win_hwnd(&existing) {
                hotkey::force_foreground_hwnd(h);
            }
            let _ = existing.set_focus();
            let _ = existing.eval("window.__todotShowAlert && window.__todotShowAlert();");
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

        if let Ok(win) = builder.build() {
            place_overlay(&app_handle, &win, prev_hwnd);
            let _ = win.show();
            if let Some(h) = get_win_hwnd(&win) {
                hotkey::force_foreground_hwnd(h);
            }
            let _ = win.set_focus();
        }
    });
}

pub fn close_alert_overlay(app: &tauri::AppHandle, restore_prev_focus: bool) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mut prev_hwnd = 0isize;
        if let Some(alert_state) = app_handle.try_state::<ManagedAlert>() {
            if let Ok(mut rt) = alert_state.runtime.lock() {
                if let Some(payload) = rt.current_payload.take() {
                    if !payload.preview {
                        for it in payload.items {
                            rt.triggered.insert(it.id, it.due_at);
                        }
                    }
                }
                prev_hwnd = rt.prev_hwnd;
                rt.prev_hwnd = 0;
            }
        }

        let mut overlay_hwnd = 0isize;
        if let Some(win) = app_handle.get_webview_window(ALERT_WINDOW_LABEL) {
            overlay_hwnd = get_win_hwnd(&win).unwrap_or(0);
            let _ = win.close();
        }

        if restore_prev_focus && prev_hwnd != 0 {
            hotkey::restore_foreground_hwnd(prev_hwnd, overlay_hwnd);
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
}
