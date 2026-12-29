//! 到期未完成的全屏提醒
//! - 后台轻量化定时巡检到期任务（按 `(item_id, due_at)` 去重，绝不重复轰炸；修改或延后截止时间后重新生效）
//! - 启动时对早于今天的跨天历史遗留任务静默登记，避免每次重启误弹窗
//! - 在用户当前正在工作的显示器上弹出透明无边框的全屏提醒（支持一键完成 / 延后 / 打开 / Esc 回退原窗口）

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use chrono::{Local, NaiveDateTime};
use tauri::{Manager, WebviewWindow};

use crate::hotkey;
use crate::models::{AlertPayload, AlertTaskItem, TodoItem};
use crate::overlay;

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

/// 收起提醒：窗口留着，画面停掉
fn hide_overlay_window(win: &WebviewWindow) {
    overlay::hide(win);
    let _ = win.eval("window.__todotAlertDormant && window.__todotAlertDormant();");
}

/// 在主线程上把已就绪的全屏提醒窗显示出来并拉到最前
fn present_overlay_on_main(app: &tauri::AppHandle, win: &WebviewWindow, prev_hwnd: isize, eval_show: bool) {
    overlay::present(app, win, prev_hwnd);
    if eval_show {
        let _ = win.eval("window.__todotShowAlert && window.__todotShowAlert();");
    }
}

/// 把全屏提醒窗的显示派发出去（Windows 上绝不在主线程或 WebView2 IPC 回调里同步 build 新窗口，避免 COM 重入卡死）
pub fn show_alert_overlay(app: &tauri::AppHandle, payload: AlertPayload) {
    let prev_hwnd = hotkey::get_foreground_hwnd();
    let overlay_hwnd = app
        .get_webview_window(ALERT_WINDOW_LABEL)
        .and_then(|w| overlay::hwnd(&w))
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
            let built = overlay::build(&app_bg, ALERT_WINDOW_LABEL, "alert.html", "TODOT 到期提醒");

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

            let built = overlay::build(&app_handle, ALERT_WINDOW_LABEL, "alert.html", "TODOT 到期提醒");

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
            overlay_hwnd = overlay::hwnd(&win).unwrap_or(0);
            hide_overlay_window(&win);
        }

        if restore_prev_focus && prev_hwnd != 0 {
            let main_hwnd = app_handle
                .get_webview_window("main")
                .and_then(|w| overlay::hwnd(&w))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(id: &str, due_at: &str, done: bool) -> TodoItem {
        TodoItem {
            id: id.to_string(),
            text: format!("Task {}", id),
            notes: String::new(),
            verify_note: String::new(),
            created_at: "2026-12-25T09:00".to_string(),
            created_date: "2026-12-25".to_string(),
            started_at: "2026-12-25T09:00".to_string(),
            initial_due_at: due_at.to_string(),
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
