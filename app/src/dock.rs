//! 屏幕边缘自动吸附与滑出/收起引擎（macOS 上换成屏边一道墨痕，见 edge.rs）
//! - 拖动主窗口靠近左 / 右 / 上屏幕边缘松手后，自动贴边吸附
//! - 鼠标移开且非编辑态时，平滑滑入屏幕边缘仅保留 10px 极简光学句柄
//! - 鼠标滑到边缘句柄时，丝滑划出恢复完整窗口；拖离边缘即自动解除吸附

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(not(target_os = "macos"))]
use std::thread;
use std::time::{Duration, Instant};

use tauri::WebviewWindow;
#[cfg(not(target_os = "macos"))]
use tauri::{Manager, PhysicalPosition};

#[cfg(not(target_os = "macos"))]
const SNAP_THRESHOLD_LOGICAL: f64 = 24.0;
#[cfg(not(target_os = "macos"))]
const PEEK_WIDTH_LOGICAL: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockEdge {
    None,
    Left,
    Right,
    Top,
}

impl DockEdge {
    pub fn as_str(&self) -> &'static str {
        match self {
            DockEdge::None => "none",
            DockEdge::Left => "left",
            DockEdge::Right => "right",
            DockEdge::Top => "top",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "left" => DockEdge::Left,
            "right" => DockEdge::Right,
            "top" => DockEdge::Top,
            _ => DockEdge::None,
        }
    }
}

pub struct DockInner {
    pub enabled: bool,
    pub edge: DockEdge,
    pub retracted: bool,
    pub editing_input: bool,
    /// macOS 直接问系统鼠标在哪，用不着它
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub frontend_hovered: bool,
    pub pending_snap_check: bool,
    pub last_user_move: Instant,
    pub last_programmatic_move: Instant,
    pub outside_since: Option<Instant>,
    /// 刚启动、刚被唤出的一小会儿，先不收
    pub grace_until: Instant,
    /// 不是用鼠标碰开的，等鼠标进来过一回再谈收起（macOS 的记在 edge.rs）
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub await_entry: bool,
}

pub struct ManagedDock {
    pub inner: Mutex<DockInner>,
    pub animating: Arc<AtomicBool>,
    pub anim_gen: Arc<AtomicU64>,
}

impl ManagedDock {
    pub fn new(enabled: bool, initial_edge: &str) -> Self {
        let now = Instant::now();
        let edge = if enabled {
            DockEdge::from_str(initial_edge)
        } else {
            DockEdge::None
        };
        Self {
            inner: Mutex::new(DockInner {
                enabled,
                edge,
                retracted: false,
                editing_input: false,
                frontend_hovered: false,
                pending_snap_check: false,
                last_user_move: now - Duration::from_secs(10),
                last_programmatic_move: now - Duration::from_secs(10),
                outside_since: None,
                grace_until: now + Duration::from_secs(2),
                await_entry: false,
            }),
            animating: Arc::new(AtomicBool::new(false)),
            anim_gen: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn is_programmatic_move(&self) -> bool {
        if self.animating.load(Ordering::SeqCst) {
            return true;
        }
        self.inner
            .lock()
            .map(|g| g.last_programmatic_move.elapsed() < Duration::from_millis(140))
            .unwrap_or(false)
    }

    /// 用快捷键唤出来的：鼠标多半在别处，别转眼又收回去
    pub fn hold_open(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.grace_until = g.grace_until.max(Instant::now() + Duration::from_millis(800));
            g.await_entry = true;
            g.outside_since = None;
        }
    }

    pub fn is_retracted(&self) -> bool {
        self.inner
            .lock()
            .map(|g| g.retracted && g.edge != DockEdge::None)
            .unwrap_or(false)
    }

    #[cfg(target_os = "macos")]
    pub fn touch_programmatic(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.last_programmatic_move = Instant::now();
        }
    }

    pub fn mark_user_moved(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.last_user_move = Instant::now();
            g.pending_snap_check = true;
            g.outside_since = None;
        }
    }

    pub fn set_editing(&self, editing: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.editing_input = editing;
            if editing {
                g.outside_since = None;
            }
        }
    }

    pub fn set_frontend_hovered(&self, hovered: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.frontend_hovered = hovered;
            if hovered {
                g.outside_since = None;
            }
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.enabled = enabled;
            if !enabled {
                g.edge = DockEdge::None;
                g.retracted = false;
                g.pending_snap_check = false;
            }
        }
    }

    pub fn clear_dock(&self) {
        self.anim_gen.fetch_add(1, Ordering::SeqCst);
        self.animating.store(false, Ordering::SeqCst);
        if let Ok(mut g) = self.inner.lock() {
            g.edge = DockEdge::None;
            g.retracted = false;
            g.pending_snap_check = false;
            g.outside_since = None;
        }
    }
}

#[cfg(target_os = "windows")]
pub fn monitor_rect_for_window(win: &WebviewWindow) -> Option<(i32, i32, i32, i32)> {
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

    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let hmon = MonitorFromWindow(hwnd.0 as isize, 2 /* MONITOR_DEFAULTTONEAREST */);
            if hmon != 0 {
                let mut info = MONITORINFO {
                    cb_size: std::mem::size_of::<MONITORINFO>() as u32,
                    rc_monitor: RECT::default(),
                    rc_work: RECT::default(),
                    dw_flags: 0,
                };
                if GetMonitorInfoW(hmon, &mut info) != 0 {
                    let r = info.rc_monitor;
                    return Some((r.left, r.top, r.right, r.bottom));
                }
            }
        }
    }
    fallback_monitor_rect(win)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn monitor_rect_for_window(win: &WebviewWindow) -> Option<(i32, i32, i32, i32)> {
    fallback_monitor_rect(win)
}

#[cfg(not(target_os = "macos"))]
fn fallback_monitor_rect(win: &WebviewWindow) -> Option<(i32, i32, i32, i32)> {
    let mon = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten())?;
    let p = mon.position();
    let s = mon.size();
    Some((p.x, p.y, p.x + s.width as i32, p.y + s.height as i32))
}

#[cfg(target_os = "windows")]
fn cursor_and_lbutton() -> Option<(i32, i32, bool)> {
    #[repr(C)]
    #[derive(Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(lp_point: *mut POINT) -> i32;
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }

    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) != 0 {
            let down = (GetAsyncKeyState(0x01 /* VK_LBUTTON */) as u16 & 0x8000) != 0;
            return Some((pt.x, pt.y, down));
        }
    }
    None
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn cursor_and_lbutton() -> Option<(i32, i32, bool)> {
    None
}

pub fn notify_frontend_dock(win: &WebviewWindow, edge: DockEdge, retracted: bool) {
    let js = format!(
        "window.__todotDockState && window.__todotDockState({{ edge: '{}', retracted: {} }});",
        edge.as_str(),
        retracted
    );
    let _ = win.eval(&js);
}

#[cfg(not(target_os = "macos"))]
fn animate_move_to(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    dock: &ManagedDock,
    target_x: i32,
    target_y: i32,
    edge: DockEdge,
    retracted: bool,
) {
    let Ok(cur) = win.outer_position() else {
        return;
    };
    let start_x = cur.x;
    let start_y = cur.y;

    if (start_x - target_x).abs() <= 1 && (start_y - target_y).abs() <= 1 {
        if let Ok(mut g) = dock.inner.lock() {
            g.retracted = retracted;
            g.last_programmatic_move = Instant::now();
        }
        let _ = win.set_position(PhysicalPosition::new(target_x, target_y));
        notify_frontend_dock(win, edge, retracted);
        return;
    }

    let my_gen = dock.anim_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let gen_ref = Arc::clone(&dock.anim_gen);
    let anim_flag = Arc::clone(&dock.animating);
    anim_flag.store(true, Ordering::SeqCst);
    if let Ok(mut g) = dock.inner.lock() {
        g.retracted = retracted;
        g.last_programmatic_move = Instant::now();
    }

    // 划出前先立即切换回内容态，避免滑出中途看到句柄
    if !retracted {
        notify_frontend_dock(win, edge, false);
    }

    let win_clone = win.clone();
    let app_clone = app.clone();
    thread::spawn(move || {
        let steps: u32 = 13;
        let frame_ms: u64 = 11;
        for step in 1..=steps {
            if gen_ref.load(Ordering::SeqCst) != my_gen {
                return;
            }
            let t = step as f64 / steps as f64;
            let eased = 1.0 - (1.0 - t).powi(3);
            let x = (start_x as f64 + (target_x - start_x) as f64 * eased).round() as i32;
            let y = (start_y as f64 + (target_y - start_y) as f64 * eased).round() as i32;
            if let Some(dm) = app_clone.try_state::<ManagedDock>() {
                if let Ok(mut g) = dm.inner.lock() {
                    g.last_programmatic_move = Instant::now();
                }
            }
            let _ = win_clone.set_position(PhysicalPosition::new(x, y));
            if step < steps {
                thread::sleep(Duration::from_millis(frame_ms));
            }
        }
        if gen_ref.load(Ordering::SeqCst) == my_gen {
            if let Some(dm) = app_clone.try_state::<ManagedDock>() {
                if let Ok(mut g) = dm.inner.lock() {
                    g.last_programmatic_move = Instant::now();
                }
            }
            let _ = win_clone.set_position(PhysicalPosition::new(target_x, target_y));
            anim_flag.store(false, Ordering::SeqCst);
            if retracted {
                notify_frontend_dock(&win_clone, edge, true);
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn target_coords_for_edge(
    edge: DockEdge,
    retracted: bool,
    pos: PhysicalPosition<i32>,
    win_w: i32,
    win_h: i32,
    mon: (i32, i32, i32, i32),
    scale: f64,
) -> (i32, i32) {
    let (ml, mt, mr, mb) = mon;
    let peek = (PEEK_WIDTH_LOGICAL * scale).round().max(8.0) as i32;
    let clamped_y = pos.y.clamp(mt, (mb - win_h).max(mt));
    let clamped_x = pos.x.clamp(ml, (mr - win_w).max(ml));

    match edge {
        DockEdge::Left => {
            let x = if retracted { ml - (win_w - peek) } else { ml };
            (x, clamped_y)
        }
        DockEdge::Right => {
            let x = if retracted { mr - peek } else { mr - win_w };
            (x, clamped_y)
        }
        DockEdge::Top => {
            let y = if retracted { mt - (win_h - peek) } else { mt };
            (clamped_x, y)
        }
        DockEdge::None => (pos.x, pos.y),
    }
}

#[cfg(target_os = "macos")]
pub fn expand_if_retracted(app: &tauri::AppHandle) {
    crate::edge::open(app, false);
}

#[cfg(target_os = "macos")]
pub use crate::edge::{hold_open, spawn_watcher as spawn_dock_watcher, tuck};

#[cfg(not(target_os = "macos"))]
pub fn hold_open(app: &tauri::AppHandle) {
    if let Some(dock) = app.try_state::<ManagedDock>() {
        dock.hold_open();
    }
}

/// 贴着边的收回屏边；没贴边就什么也不做，返回 false
#[cfg(not(target_os = "macos"))]
pub fn tuck(app: &tauri::AppHandle) -> bool {
    slide(app, true)
}

/// 强制将停靠状态下的主窗口展开（例如点击打开明细或关闭吸附开关时）
#[cfg(not(target_os = "macos"))]
pub fn expand_if_retracted(app: &tauri::AppHandle) {
    slide(app, false);
}

/// 贴着边的主窗口滑进（`away`）或滑出屏边；没贴边、或已经在那头了，返回 false
#[cfg(not(target_os = "macos"))]
fn slide(app: &tauri::AppHandle, away: bool) -> bool {
    let Some(win) = app.get_webview_window("main") else {
        return false;
    };
    let Some(dock) = app.try_state::<ManagedDock>() else {
        return false;
    };
    let (edge, retracted) = match dock.inner.lock() {
        Ok(g) => (g.edge, g.retracted),
        Err(_) => return false,
    };
    if edge == DockEdge::None || retracted == away {
        return false;
    }
    let Ok(pos) = win.outer_position() else {
        return false;
    };
    let Ok(size) = win.outer_size() else {
        return false;
    };
    let Some(mon) = monitor_rect_for_window(&win) else {
        return false;
    };
    let scale = win.scale_factor().unwrap_or(1.0);
    let (tx, ty) = target_coords_for_edge(
        edge,
        away,
        pos,
        size.width as i32,
        size.height as i32,
        mon,
        scale,
    );
    animate_move_to(app, &win, &dock, tx, ty, edge, away);
    true
}

/// 启动后台边缘吸附与悬停划出守护线程
#[cfg(not(target_os = "macos"))]
pub fn spawn_dock_watcher<F>(app: tauri::AppHandle, on_persist_dock: F)
where
    F: Fn(DockEdge, i32, i32) + Send + Sync + 'static,
{
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(90));

        let Some(win) = app.get_webview_window("main") else {
            continue;
        };
        let Some(dock) = app.try_state::<ManagedDock>() else {
            continue;
        };

        if !win.is_visible().unwrap_or(false) || dock.animating.load(Ordering::SeqCst) {
            continue;
        }

        let cursor_info = cursor_and_lbutton();
        let lbutton_down = cursor_info.map(|c| c.2).unwrap_or(false);
        if lbutton_down {
            continue;
        }

        let (enabled, cur_edge, cur_retracted, pending_snap, last_move, editing, fe_hovered, grace) = {
            let Ok(g) = dock.inner.lock() else { continue };
            (
                g.enabled,
                g.edge,
                g.retracted,
                g.pending_snap_check,
                g.last_user_move,
                g.editing_input,
                g.frontend_hovered,
                g.grace_until,
            )
        };

        if !enabled {
            continue;
        }

        let Ok(pos) = win.outer_position() else {
            continue;
        };
        let Ok(size) = win.outer_size() else {
            continue;
        };
        let Some(mon) = monitor_rect_for_window(&win) else {
            continue;
        };
        let scale = win.scale_factor().unwrap_or(1.0);
        let win_w = size.width as i32;
        let win_h = size.height as i32;

        // 1. 拖动结束后判定是否吸附到左/右/上边缘
        if pending_snap && last_move.elapsed() >= Duration::from_millis(160) {
            let (ml, mt, mr, _mb) = mon;
            let snap_px = (SNAP_THRESHOLD_LOGICAL * scale).round() as i32;

            let detected = if pos.x <= ml + snap_px {
                DockEdge::Left
            } else if pos.x + win_w >= mr - snap_px {
                DockEdge::Right
            } else if pos.y <= mt + snap_px {
                DockEdge::Top
            } else {
                DockEdge::None
            };

            if let Ok(mut g) = dock.inner.lock() {
                g.pending_snap_check = false;
                g.edge = detected;
                g.outside_since = None;
            }

            if detected != DockEdge::None {
                let (sx, sy) =
                    target_coords_for_edge(detected, false, pos, win_w, win_h, mon, scale);
                animate_move_to(&app, &win, &dock, sx, sy, detected, false);
                on_persist_dock(detected, sx, sy);
            } else {
                notify_frontend_dock(&win, DockEdge::None, false);
                on_persist_dock(DockEdge::None, pos.x, pos.y);
            }
            continue;
        }

        if cur_edge == DockEdge::None {
            continue;
        }

        // 2. 吸附态下：检测鼠标是否在窗口区域内（收起时给 8px 边缘容差，轻碰屏边即划出）
        let cursor_inside = if let Some((cx, cy, _)) = cursor_info {
            let margin = if cur_retracted {
                (8.0 * scale).round() as i32
            } else {
                4
            };
            cx >= pos.x - margin
                && cx <= pos.x + win_w + margin
                && cy >= pos.y - margin
                && cy <= pos.y + win_h + margin
        } else {
            fe_hovered
        };

        if cur_retracted {
            if cursor_inside {
                let (ex, ey) =
                    target_coords_for_edge(cur_edge, false, pos, win_w, win_h, mon, scale);
                animate_move_to(&app, &win, &dock, ex, ey, cur_edge, false);
            }
        } else {
            let is_focused = win.is_focused().unwrap_or(false);
            let in_grace = Instant::now() < grace;
            let awaiting = dock
                .inner
                .lock()
                .map(|mut g| {
                    if !in_grace {
                        g.await_entry &= is_focused;
                    }
                    g.await_entry &= !cursor_inside;
                    g.await_entry
                })
                .unwrap_or(false);
            let keep_open = cursor_inside || (is_focused && editing) || awaiting || in_grace;

            if keep_open {
                if let Ok(mut g) = dock.inner.lock() {
                    g.outside_since = None;
                }
            } else {
                let should_retract = if let Ok(mut g) = dock.inner.lock() {
                    let since = *g.outside_since.get_or_insert_with(Instant::now);
                    let delay_ms = if is_focused { 620 } else { 360 };
                    since.elapsed() >= Duration::from_millis(delay_ms)
                } else {
                    false
                };

                if should_retract {
                    let (rx, ry) =
                        target_coords_for_edge(cur_edge, true, pos, win_w, win_h, mon, scale);
                    animate_move_to(&app, &win, &dock, rx, ry, cur_edge, true);
                }
            }
        }
    });
}
