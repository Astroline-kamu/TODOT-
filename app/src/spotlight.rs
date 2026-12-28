//! 类 macOS Spotlight 屏幕中心快速输入弹窗管理
//! - 全局快捷键（默认 Ctrl+Space）在当前工作的显示器屏幕中上方弹出
//! - 点击弹窗外的任意空白区域自动失焦隐藏，草稿实时落盘 SQLite 绝不丢失
//! - 再次按 Ctrl+Space 或按 Esc 即可无缝收起并恢复原前台窗口焦点

use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{
    LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::hotkey;

pub const QUICK_ADD_WINDOW_LABEL: &str = "quick-add";
pub const SPOTLIGHT_WIDTH: f64 = 560.0;
pub const SPOTLIGHT_MIN_HEIGHT: f64 = 110.0;
pub const SPOTLIGHT_MAX_HEIGHT: f64 = 540.0;
const SPOTLIGHT_TOP: f64 = 0.23;

pub struct SpotlightState {
    pub prev_hwnd: isize,
    pub opened_at: Option<Instant>,
    pub current_height: f64,
}

impl Default for SpotlightState {
    fn default() -> Self {
        Self {
            prev_hwnd: 0,
            opened_at: None,
            current_height: SPOTLIGHT_MIN_HEIGHT,
        }
    }
}

pub struct ManagedSpotlight {
    pub inner: Mutex<SpotlightState>,
    /// 防止 Windows 上异步创建 `quick-add` 期间并发重复建窗
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub creating: AtomicBool,
}

impl Default for ManagedSpotlight {
    fn default() -> Self {
        Self {
            inner: Mutex::new(SpotlightState::default()),
            creating: AtomicBool::new(false),
        }
    }
}

#[cfg(target_os = "windows")]
fn active_monitor_rect(app: &tauri::AppHandle, ref_hwnd: isize) -> (i32, i32, i32, i32) {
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

    unsafe {
        let mut hmon = if ref_hwnd != 0 {
            MonitorFromWindow(ref_hwnd, 2 /* MONITOR_DEFAULTTONEAREST */)
        } else {
            0
        };
        if hmon == 0 {
            hmon = MonitorFromWindow(0, 1 /* MONITOR_DEFAULTTOPRIMARY */);
        }
        if hmon != 0 {
            let mut info = MONITORINFO {
                cb_size: std::mem::size_of::<MONITORINFO>() as u32,
                rc_monitor: RECT::default(),
                rc_work: RECT::default(),
                dw_flags: 0,
            };
            if GetMonitorInfoW(hmon, &mut info) != 0 {
                let r = info.rc_work;
                return (r.left, r.top, r.right, r.bottom);
            }
        }
    }

    fallback_monitor_rect(app)
}

#[cfg(not(target_os = "windows"))]
fn active_monitor_rect(app: &tauri::AppHandle, _ref_hwnd: isize) -> (i32, i32, i32, i32) {
    fallback_monitor_rect(app)
}

fn fallback_monitor_rect(app: &tauri::AppHandle) -> (i32, i32, i32, i32) {
    if let Some(mon) = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
    {
        let p = mon.position();
        let s = mon.size();
        return (p.x, p.y, p.x + s.width as i32, p.y + s.height as i32);
    }
    (0, 0, 1920, 1080)
}

fn win_hwnd(win: &WebviewWindow) -> isize {
    #[cfg(target_os = "windows")]
    {
        win.hwnd().map(|h| h.0 as isize).unwrap_or(0)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = win;
        0
    }
}

/// 某一点所在屏幕的缩放。弹窗挪过去之前还在原来那块屏上，它自己的缩放不作数
fn scale_at(app: &tauri::AppHandle, x: i32, y: i32) -> Option<f64> {
    let monitors = app.available_monitors().ok()?;
    let inside = |start: i32, len: u32, v: i32| v >= start && v < start + len as i32;
    monitors
        .iter()
        .find(|m| {
            inside(m.position().x, m.size().width, x) && inside(m.position().y, m.size().height, y)
        })
        .map(|m| m.scale_factor())
}

/// 弹窗左上角的物理坐标；`rect` 是目标屏的 (左, 上, 右, 下)，`scale` 是目标屏的缩放
fn popup_corner(rect: (i32, i32, i32, i32), scale: f64) -> (i32, i32) {
    let (left, top, right, bottom) = rect;
    let width = (SPOTLIGHT_WIDTH * scale).round() as i32;
    (
        left + ((right - left - width) / 2).max(0),
        top + ((bottom - top) as f64 * SPOTLIGHT_TOP).round() as i32,
    )
}

/// 将 Spotlight 弹窗定位到当前工作屏幕水平居中、垂直约 23% 处
fn position_spotlight_centered(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    ref_hwnd: isize,
) {
    #[cfg(target_os = "macos")]
    if crate::screen::center_at(win, SPOTLIGHT_WIDTH, SPOTLIGHT_TOP) {
        return;
    }
    let rect = active_monitor_rect(app, ref_hwnd);
    let scale = scale_at(app, (rect.0 + rect.2) / 2, (rect.1 + rect.3) / 2)
        .or_else(|| win.scale_factor().ok())
        .unwrap_or(1.0);
    let (x, y) = popup_corner(rect, scale);
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

pub fn toggle_spotlight<F>(app: &tauri::AppHandle, theme: String, apply_glass: F)
where
    F: Fn(&WebviewWindow, &str) + Send + Sync + 'static,
{
    let prev_hwnd = hotkey::get_foreground_hwnd();
    if app.get_webview_window(QUICK_ADD_WINDOW_LABEL).is_some() {
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(existing) = app_handle.get_webview_window(QUICK_ADD_WINDOW_LABEL) else {
                return;
            };
            let is_vis = existing.is_visible().unwrap_or(false);
            if is_vis {
                hide_spotlight_inner(&app_handle, true);
                return;
            }

            let spot_hwnd = win_hwnd(&existing);
            let h = if let Some(sm) = app_handle.try_state::<ManagedSpotlight>() {
                if let Ok(mut g) = sm.inner.lock() {
                    if prev_hwnd != 0 && prev_hwnd != spot_hwnd {
                        g.prev_hwnd = prev_hwnd;
                    }
                    g.opened_at = Some(Instant::now());
                    g.current_height
                } else {
                    SPOTLIGHT_MIN_HEIGHT
                }
            } else {
                SPOTLIGHT_MIN_HEIGHT
            };

            let _ = existing.set_size(LogicalSize::new(SPOTLIGHT_WIDTH, h));
            position_spotlight_centered(&app_handle, &existing, prev_hwnd);
            apply_glass(&existing, &theme);
            let _ = existing.show();
            let _ = existing.unminimize();
            hotkey::force_foreground_hwnd(spot_hwnd);
            let _ = existing.set_focus();
            let js = format!(
                "window.__todotSpotlightOpen && window.__todotSpotlightOpen('{}');",
                theme
            );
            let _ = existing.eval(&js);
        });
        return;
    }

    #[cfg(target_os = "windows")]
    {
        use std::sync::atomic::Ordering;
        let Some(sm) = app.try_state::<ManagedSpotlight>() else {
            return;
        };
        if sm.creating.swap(true, Ordering::SeqCst) {
            return;
        }
        let app_bg = app.clone();
        std::thread::spawn(move || {
            let built = WebviewWindowBuilder::new(
                &app_bg,
                QUICK_ADD_WINDOW_LABEL,
                WebviewUrl::App("spotlight.html".into()),
            )
            .title("TODOT 快速输入")
            .inner_size(SPOTLIGHT_WIDTH, SPOTLIGHT_MIN_HEIGHT)
            .decorations(false)
            .transparent(false)
            .shadow(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false)
            .build();

            let app_main = app_bg.clone();
            match built {
                Ok(win) => {
                    let _ = app_bg.run_on_main_thread(move || {
                        let spot_hwnd = win_hwnd(&win);
                        if let Some(sm) = app_main.try_state::<ManagedSpotlight>() {
                            sm.creating.store(false, Ordering::SeqCst);
                            if let Ok(mut g) = sm.inner.lock() {
                                if prev_hwnd != 0 && prev_hwnd != spot_hwnd {
                                    g.prev_hwnd = prev_hwnd;
                                }
                                g.opened_at = Some(Instant::now());
                                g.current_height = SPOTLIGHT_MIN_HEIGHT;
                            }
                        }
                        position_spotlight_centered(&app_main, &win, prev_hwnd);
                        apply_glass(&win, &theme);
                        let _ = win.show();
                        hotkey::force_foreground_hwnd(spot_hwnd);
                        let _ = win.set_focus();
                    });
                }
                Err(_) => {
                    if let Some(sm) = app_bg.try_state::<ManagedSpotlight>() {
                        sm.creating.store(false, Ordering::SeqCst);
                    }
                }
            }
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if app_handle.get_webview_window(QUICK_ADD_WINDOW_LABEL).is_some() {
                return;
            }
            let builder = WebviewWindowBuilder::new(
                &app_handle,
                QUICK_ADD_WINDOW_LABEL,
                WebviewUrl::App("spotlight.html".into()),
            )
            .title("TODOT 快速输入")
            .inner_size(SPOTLIGHT_WIDTH, SPOTLIGHT_MIN_HEIGHT)
            .decorations(false)
            .transparent(false)
            .shadow(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false);

            #[cfg(target_os = "macos")]
            let built = crate::screen::build_floating(&app_handle, || builder.build());
            #[cfg(not(target_os = "macos"))]
            let built = builder.build();

            if let Ok(win) = built {
                let spot_hwnd = win_hwnd(&win);
                if let Some(sm) = app_handle.try_state::<ManagedSpotlight>() {
                    if let Ok(mut g) = sm.inner.lock() {
                        if prev_hwnd != 0 && prev_hwnd != spot_hwnd {
                            g.prev_hwnd = prev_hwnd;
                        }
                        g.opened_at = Some(Instant::now());
                        g.current_height = SPOTLIGHT_MIN_HEIGHT;
                    }
                }
                position_spotlight_centered(&app_handle, &win, prev_hwnd);
                apply_glass(&win, &theme);
                let _ = win.show();
                hotkey::force_foreground_hwnd(spot_hwnd);
                let _ = win.set_focus();
            }
        });
    }
}

pub fn hide_spotlight_inner(app: &tauri::AppHandle, restore_prev_focus: bool) {
    let mut prev_hwnd = 0isize;
    if let Some(sm) = app.try_state::<ManagedSpotlight>() {
        if let Ok(mut g) = sm.inner.lock() {
            prev_hwnd = g.prev_hwnd;
            g.prev_hwnd = 0;
            g.opened_at = None;
        }
    }

    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mut spot_hwnd = 0isize;
        if let Some(win) = app_handle.get_webview_window(QUICK_ADD_WINDOW_LABEL) {
            spot_hwnd = win_hwnd(&win);
            let _ = win.hide();
        }

        if restore_prev_focus && prev_hwnd != 0 {
            let main_hwnd = app_handle
                .get_webview_window("main")
                .map(|w| win_hwnd(&w))
                .unwrap_or(0);
            if main_hwnd != 0 && prev_hwnd == main_hwnd {
                if let Some(main_win) = app_handle.get_webview_window("main") {
                    crate::show_main_focused(&main_win);
                }
            } else {
                hotkey::restore_foreground_hwnd(prev_hwnd, spot_hwnd);
            }
        }
    });
}

pub fn hide_spotlight_on_blur(app: &tauri::AppHandle) {
    // 去看附件里的大图了，看完还回来
    if crate::viewer::is_open(app) {
        return;
    }
    let should_hide = app
        .try_state::<ManagedSpotlight>()
        .and_then(|sm| {
            sm.inner.lock().ok().map(|g| {
                g.opened_at
                    .map(|t| t.elapsed() >= Duration::from_millis(260))
                    .unwrap_or(true)
            })
        })
        .unwrap_or(true);

    if should_hide {
        hide_spotlight_inner(app, false);
    }
}

pub fn reset_spotlight_height(app: &tauri::AppHandle) {
    if let Some(sm) = app.try_state::<ManagedSpotlight>() {
        if let Ok(mut g) = sm.inner.lock() {
            g.current_height = SPOTLIGHT_MIN_HEIGHT;
        }
    }
}

pub fn resize_spotlight_height<F>(app: &tauri::AppHandle, height: f64, theme: &str, apply_glass: F)
where
    F: Fn(&WebviewWindow, &str),
{
    let clamped = height.round().clamp(SPOTLIGHT_MIN_HEIGHT, SPOTLIGHT_MAX_HEIGHT);
    if let Some(sm) = app.try_state::<ManagedSpotlight>() {
        if let Ok(mut g) = sm.inner.lock() {
            if (g.current_height - clamped).abs() < 1.5 {
                return;
            }
            g.current_height = clamped;
        }
    }
    if let Some(win) = app.get_webview_window(QUICK_ADD_WINDOW_LABEL) {
        let _ = win.set_size(LogicalSize::new(SPOTLIGHT_WIDTH, clamped));
        // Windows 11 亚克力窗口动态改尺寸后必须重新刷一次合成层，防止新增区域变黑断层
        apply_glass(&win, theme);
    }
}

pub fn sync_spotlight_theme<F>(app: &tauri::AppHandle, theme: &str, apply_glass: F)
where
    F: Fn(&WebviewWindow, &str),
{
    if let Some(win) = app.get_webview_window(QUICK_ADD_WINDOW_LABEL) {
        apply_glass(&win, theme);
        let js = format!(
            "window.__todotSpotlightTheme && window.__todotSpotlightTheme('{}');",
            theme
        );
        let _ = win.eval(&js);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_is_centered_by_the_target_screens_own_scale() {
        // 100% 缩放的主屏
        assert_eq!(popup_corner((0, 0, 1920, 1080), 1.0), (680, 248));
        // 右边一块 200% 缩放的 4K：弹窗占 1120 物理像素
        assert_eq!(popup_corner((1920, 0, 5760, 2160), 2.0), (3280, 497));
        // 屏幕比弹窗还窄时贴着左边，不跑出去
        assert_eq!(popup_corner((0, 0, 500, 800), 1.0).0, 0);
    }
}
