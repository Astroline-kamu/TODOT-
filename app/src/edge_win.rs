//! Windows：贴边的 TODOT 收成屏边一小道墨痕（与 macOS `edge.rs` 体验一致）。
//! - 拖动主窗口靠近左 / 右 / 上屏边松手自动吸附；鼠标移开后隐藏主窗口，在屏边浮现 `mark.html` 墨痕小把手
//! - 多屏场景下鼠标移到哪块屏，墨痕就自动跟到哪块屏的同侧屏边；鼠标停够 130ms 即在该屏平滑展开清单
//! - 墨痕窗口设为点击穿透 + 工具窗 + 不夺焦点，不占任务栏、不进 Alt+Tab、不挡底下软件滚动条
//! - 全程使用 Win32 物理屏幕像素 + `rcWork`（自动避开任务栏）+ Per-Monitor DPI 缩放

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::dock::{notify_frontend_dock, DockEdge, ManagedDock};
use crate::hotkey;

pub const MARK_WINDOW_LABEL: &str = "edge-mark";
const MARK_THICK_LOGICAL: f64 = 18.0;
const MARK_LONG_LOGICAL: f64 = 112.0;
const SNAP_LOGICAL: f64 = 24.0;
/// 鼠标停够这么久才算“碰一下”；多屏之间路过不会误开
const DWELL: Duration = Duration::from_millis(130);
/// 展开、收起时顺着屏边挪的一小段（逻辑像素）
const SLIDE_LOGICAL: f64 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl WinRect {
    fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    fn center(&self) -> (i32, i32) {
        (
            self.left + self.width() / 2,
            self.top + self.height() / 2,
        )
    }

    fn contains(&self, x: i32, y: i32, pad: i32) -> bool {
        x >= self.left - pad
            && x <= self.right + pad
            && y >= self.top - pad
            && y <= self.bottom + pad
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct MonitorArea {
    monitor: WinRect,
    work: WinRect,
    scale: f64,
}

#[derive(Default)]
struct EdgeInner {
    /// 停在屏边的哪一截：0 为左 / 上端，1 为右 / 下端
    along: Option<f64>,
    /// 墨痕此刻在屏幕上的物理矩形
    mark: Option<WinRect>,
    touched_since: Option<Instant>,
    /// 不是用鼠标碰开的（托盘、提醒、二次启动唤醒），等鼠标进来过一回或失焦后再谈收起
    await_entry: bool,
}

#[derive(Default)]
pub struct ManagedEdge {
    inner: Mutex<EdgeInner>,
    mark_shown: Arc<AtomicBool>,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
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
    fn GetCursorPos(lp_point: *mut POINT) -> i32;
    fn GetAsyncKeyState(vkey: i32) -> i16;
    fn MonitorFromPoint(pt: POINT, dw_flags: u32) -> isize;
    fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
    fn EnumDisplayMonitors(
        hdc: isize,
        lprc_clip: *const RECT,
        lpfn_enum: unsafe extern "system" fn(isize, isize, *mut RECT, isize) -> i32,
        dw_data: isize,
    ) -> i32;
    fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MONITORINFO) -> i32;
    fn GetWindowRect(hwnd: isize, lp_rect: *mut RECT) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        hwnd_insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn IsWindowEnabled(hwnd: isize) -> i32;
    fn GetForegroundWindow() -> isize;
    fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
    #[cfg(target_pointer_width = "64")]
    fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
    #[cfg(target_pointer_width = "64")]
    fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
    #[cfg(target_pointer_width = "32")]
    fn GetWindowLongW(hwnd: isize, n_index: i32) -> i32;
    #[cfg(target_pointer_width = "32")]
    fn SetWindowLongW(hwnd: isize, n_index: i32, dw_new_long: i32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetModuleHandleA(lp_module_name: *const u8) -> isize;
    fn LoadLibraryA(lp_lib_file_name: *const u8) -> isize;
    fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
}

const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;

const HWND_TOPMOST: isize = -1;
const HWND_NOTOPMOST: isize = -2;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const SW_SHOW: i32 = 5;

unsafe fn get_ex_style(hwnd: isize) -> isize {
    #[cfg(target_pointer_width = "64")]
    {
        GetWindowLongPtrW(hwnd, GWL_EXSTYLE)
    }
    #[cfg(target_pointer_width = "32")]
    {
        GetWindowLongW(hwnd, GWL_EXSTYLE) as isize
    }
}

unsafe fn set_ex_style(hwnd: isize, style: isize) {
    #[cfg(target_pointer_width = "64")]
    {
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
    }
    #[cfg(target_pointer_width = "32")]
    {
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, style as i32);
    }
}

fn monitor_scale(hmon: isize) -> f64 {
    type GetDpiForMonitorFn =
        unsafe extern "system" fn(isize, u32, *mut u32, *mut u32) -> i32;
    unsafe {
        let mut hmod = GetModuleHandleA(b"shcore.dll\0".as_ptr());
        if hmod == 0 {
            hmod = LoadLibraryA(b"shcore.dll\0".as_ptr());
        }
        if hmod != 0 {
            let proc = GetProcAddress(hmod, b"GetDpiForMonitor\0".as_ptr());
            if !proc.is_null() {
                let func: GetDpiForMonitorFn = std::mem::transmute(proc);
                let mut dpi_x: u32 = 96;
                let mut dpi_y: u32 = 96;
                // MDT_EFFECTIVE_DPI = 0, S_OK = 0
                if func(hmon, 0, &mut dpi_x, &mut dpi_y) == 0 && dpi_x >= 48 {
                    return (dpi_x as f64 / 96.0).clamp(0.75, 4.0);
                }
            }
        }
    }
    1.0
}

fn monitor_area_from_handle(hmon: isize) -> Option<MonitorArea> {
    if hmon == 0 {
        return None;
    }
    unsafe {
        let mut info = MONITORINFO {
            cb_size: std::mem::size_of::<MONITORINFO>() as u32,
            rc_monitor: RECT::default(),
            rc_work: RECT::default(),
            dw_flags: 0,
        };
        if GetMonitorInfoW(hmon, &mut info) != 0 {
            let m = info.rc_monitor;
            let r = info.rc_work;
            return Some(MonitorArea {
                monitor: WinRect {
                    left: m.left,
                    top: m.top,
                    right: m.right,
                    bottom: m.bottom,
                },
                work: WinRect {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                },
                scale: monitor_scale(hmon),
            });
        }
    }
    None
}

fn all_monitor_areas() -> Vec<MonitorArea> {
    unsafe extern "system" fn enum_cb(
        hmon: isize,
        _hdc: isize,
        _rc: *mut RECT,
        lparam: isize,
    ) -> i32 {
        let list = &mut *(lparam as *mut Vec<MonitorArea>);
        if let Some(area) = monitor_area_from_handle(hmon) {
            list.push(area);
        }
        1
    }

    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            0,
            std::ptr::null(),
            enum_cb,
            &mut list as *mut Vec<MonitorArea> as isize,
        );
    }
    list
}

const SEAM_GAP_PX: i32 = 16;

fn spans_overlap(a0: i32, a1: i32, b0: i32, b1: i32) -> bool {
    a0.max(b0) + SEAM_GAP_PX < a1.min(b1)
}

/// 判断 `target` 的某条边是不是与另一块屏幕相邻的共享内接缝（用完整屏幕物理框判断，不受任务栏缩进影响）
fn is_inner_seam(edge: DockEdge, target: &MonitorArea, all: &[MonitorArea]) -> bool {
    if edge == DockEdge::None || all.len() <= 1 {
        return false;
    }
    let a = target.monitor;
    all.iter().any(|other| {
        let b = other.monitor;
        if b == a {
            return false;
        }
        match edge {
            DockEdge::Left => {
                (b.right - a.left).abs() <= SEAM_GAP_PX && spans_overlap(a.top, a.bottom, b.top, b.bottom)
            }
            DockEdge::Right => {
                (b.left - a.right).abs() <= SEAM_GAP_PX && spans_overlap(a.top, a.bottom, b.top, b.bottom)
            }
            DockEdge::Top => {
                (b.bottom - a.top).abs() <= SEAM_GAP_PX && spans_overlap(a.left, a.right, b.left, b.right)
            }
            DockEdge::None => false,
        }
    })
}

/// 仅允许吸附到多屏外轮廓上的真实外边缘；两屏中间的共享接缝绝不触发吸附
fn detect_snap_edge(frame: &WinRect, area: &MonitorArea, all: &[MonitorArea]) -> DockEdge {
    let snap_px = (SNAP_LOGICAL * area.scale).round() as i32;
    let candidates = [
        (DockEdge::Left, frame.left <= area.work.left + snap_px),
        (DockEdge::Right, frame.right >= area.work.right - snap_px),
        (DockEdge::Top, frame.top <= area.work.top + snap_px),
    ];
    for (edge, near) in candidates {
        if near && !is_inner_seam(edge, area, all) {
            return edge;
        }
    }
    DockEdge::None
}

/// 为屏边墨痕挑选落脚屏幕：当前屏该侧是外边缘就跟过去，若是两屏中间接缝则稳稳留在最近的外边缘屏上
fn resolve_outer_area(
    edge: DockEdge,
    preferred: MonitorArea,
    all: &[MonitorArea],
    cursor: (i32, i32),
) -> MonitorArea {
    if !is_inner_seam(edge, &preferred, all) {
        return preferred;
    }
    all.iter()
        .copied()
        .filter(|m| !is_inner_seam(edge, m, all))
        .min_by_key(|m| {
            let (cx, cy) = m.work.center();
            let dx = (cx - cursor.0) as i64;
            let dy = (cy - cursor.1) as i64;
            dx * dx + dy * dy
        })
        .unwrap_or(preferred)
}

fn area_under_point(x: i32, y: i32) -> Option<MonitorArea> {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, 2 /* MONITOR_DEFAULTTONEAREST */);
        monitor_area_from_handle(hmon)
    }
}

fn area_for_window(win: &WebviewWindow) -> Option<MonitorArea> {
    let hwnd = win.hwnd().ok()?.0 as isize;
    unsafe {
        let hmon = MonitorFromWindow(hwnd, 2 /* MONITOR_DEFAULTTONEAREST */);
        monitor_area_from_handle(hmon)
    }
}

fn window_rect(win: &WebviewWindow) -> Option<WinRect> {
    let hwnd = win.hwnd().ok()?.0 as isize;
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r) != 0 {
            return Some(WinRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            });
        }
    }
    None
}

fn cursor_and_lbutton() -> Option<(i32, i32, bool)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) != 0 {
            let down = (GetAsyncKeyState(0x01 /* VK_LBUTTON */) as u16 & 0x8000) != 0;
            return Some((pt.x, pt.y, down));
        }
    }
    None
}

/// 检查主窗口是否正被模态对话框（文件/目录选择框）禁用或正在使用其他自有浮窗
fn is_main_modal_busy(win: &WebviewWindow) -> bool {
    let Ok(hwnd) = win.hwnd() else {
        return false;
    };
    let h = hwnd.0 as isize;
    unsafe {
        if IsWindowEnabled(h) == 0 {
            return true;
        }
        let fg = GetForegroundWindow();
        if fg != 0 && fg != h {
            let mut fg_pid = 0u32;
            GetWindowThreadProcessId(fg, &mut fg_pid);
            if fg_pid == GetCurrentProcessId() {
                // 同进程但不是主窗口（例如打开了原生文件夹/保存对话框）
                return true;
            }
        }
    }
    false
}

/// 长 `len` 的东西在 [lo, lo + span] 里，中点落在比例 `along` 处，不越界
fn along_origin(lo: i32, span: i32, len: i32, along: f64) -> i32 {
    let room = (span - len).max(0) as f64;
    let raw = span as f64 * along - len as f64 / 2.0;
    lo + raw.clamp(0.0, room).round() as i32
}

/// 贴着 `area` 的某条边放一个 `w × h` 的物理矩形（Windows y 轴向下，0 为顶/左，1 为底/右）
fn rect_at_edge(edge: DockEdge, area: &WinRect, w: i32, h: i32, along: f64) -> WinRect {
    let y = along_origin(area.top, area.height(), h, along);
    let x = along_origin(area.left, area.width(), w, along);
    let (left, top) = match edge {
        DockEdge::Left => (area.left, y),
        DockEdge::Right => (area.right - w, y),
        _ => (x, area.top),
    };
    WinRect {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

fn along_of(edge: DockEdge, area: &WinRect, frame: &WinRect) -> f64 {
    let v = match edge {
        DockEdge::Top => {
            let span = area.width().max(1) as f64;
            (frame.left as f64 + frame.width() as f64 / 2.0 - area.left as f64) / span
        }
        _ => {
            let span = area.height().max(1) as f64;
            (frame.top as f64 + frame.height() as f64 / 2.0 - area.top as f64) / span
        }
    };
    v.clamp(0.0, 1.0)
}

/// 展开时从屏边冒出来，收起时缩回去：离屏边还差的那一小段
fn slide_from(edge: DockEdge, at: (i32, i32), slide_px: f64, share: f64) -> (i32, i32) {
    let d = (slide_px * share).round() as i32;
    match edge {
        DockEdge::Left => (at.0 - d, at.1),
        DockEdge::Right => (at.0 + d, at.1),
        _ => (at.0, at.1 - d),
    }
}

fn configure_mark_win32(win: &WebviewWindow) {
    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_skip_taskbar(true);
    if let Ok(hwnd) = win.hwnd() {
        let h = hwnd.0 as isize;
        unsafe {
            // 禁止 Win11 系统强行圆角和 1px 系统描边，把造型完全交给 mark.css（靠屏边一侧平直贴合）
            let no_round: u32 = 1; // DWMWCP_DONOTROUND
            let _ = DwmSetWindowAttribute(
                h,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &no_round as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let border_none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
            let _ = DwmSetWindowAttribute(
                h,
                34, // DWMWA_BORDER_COLOR
                &border_none as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let ex = get_ex_style(h);
            let next = (ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) & !WS_EX_APPWINDOW;
            if next != ex {
                set_ex_style(h, next);
                let _ = SetWindowPos(
                    h,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }
}

fn mark_window(app: &tauri::AppHandle, edge: DockEdge) -> Option<WebviewWindow> {
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        return Some(win);
    }
    let (w, h) = match edge {
        DockEdge::Top => (MARK_LONG_LOGICAL, MARK_THICK_LOGICAL),
        _ => (MARK_THICK_LOGICAL, MARK_LONG_LOGICAL),
    };
    let win = WebviewWindowBuilder::new(app, MARK_WINDOW_LABEL, WebviewUrl::App("mark.html".into()))
        .title("TODOT 屏边墨痕")
        .initialization_script(format!("window.__todotEdge = '{}';", edge.as_str()))
        .inner_size(w, h)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focusable(false)
        .visible(false)
        .build()
        .ok()?;
    configure_mark_win32(&win);
    Some(win)
}

fn show_mark(app: &tauri::AppHandle, edge: DockEdge, area: &MonitorArea, along: f64) {
    let (w, h) = match edge {
        DockEdge::Top => (
            (MARK_LONG_LOGICAL * area.scale).round().max(64.0) as i32,
            (MARK_THICK_LOGICAL * area.scale).round().max(14.0) as i32,
        ),
        _ => (
            (MARK_THICK_LOGICAL * area.scale).round().max(14.0) as i32,
            (MARK_LONG_LOGICAL * area.scale).round().max(64.0) as i32,
        ),
    };
    let rect = rect_at_edge(edge, &area.work, w, h, along);
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    if let Ok(mut g) = state.inner.lock() {
        g.mark = Some(rect);
        g.touched_since = None;
    }
    let Some(win) = mark_window(app, edge) else {
        return;
    };
    configure_mark_win32(&win);
    let _ = win.set_size(PhysicalSize::new(w as u32, h as u32));
    let _ = win.set_position(PhysicalPosition::new(rect.left, rect.top));
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let _ = ShowWindow(hwnd.0 as isize, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd.0 as isize,
                HWND_TOPMOST,
                rect.left,
                rect.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    } else {
        let _ = win.show();
    }
    state.mark_shown.store(true, Ordering::SeqCst);
    refresh_mark(app, Some(edge));
}

pub fn hide_mark(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    if state.mark_shown.swap(false, Ordering::SeqCst) {
        if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    let _ = ShowWindow(hwnd.0 as isize, SW_HIDE);
                }
            } else {
                let _ = win.hide();
            }
        }
    }
    if let Ok(mut g) = state.inner.lock() {
        g.mark = None;
        g.touched_since = None;
    };
}

/// 清单有变动或切换主题时，让屏边墨痕同步更新数字、超时红点与配色
pub fn refresh_mark(app: &tauri::AppHandle, edge: Option<DockEdge>) {
    let shown = app
        .try_state::<ManagedEdge>()
        .map(|s| s.mark_shown.load(Ordering::SeqCst))
        .unwrap_or(false);
    if !shown {
        return;
    }
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        let edge = edge.map(|e| format!("'{}'", e.as_str())).unwrap_or_default();
        let _ = win.eval(&format!("window.__todotMark && window.__todotMark({edge});"));
    }
}

fn show_main_without_stealing_focus(win: &WebviewWindow, pos: (i32, i32), activate: bool) {
    crate::apply_windows_no_taskbar(win);
    let _ = win.set_position(PhysicalPosition::new(pos.0, pos.1));
    if activate {
        let _ = win.show();
        let _ = win.unminimize();
        if let Ok(hwnd) = win.hwnd() {
            let h = hwnd.0 as isize;
            unsafe {
                let _ = ShowWindow(h, SW_SHOW);
            }
            crate::apply_windows_no_taskbar(win);
            hotkey::force_foreground_hwnd(h);
        } else {
            crate::apply_windows_no_taskbar(win);
        }
        let _ = win.set_focus();
        return;
    }
    if let Ok(hwnd) = win.hwnd() {
        let h = hwnd.0 as isize;
        let is_topmost = win.is_always_on_top().unwrap_or(true);
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            if is_topmost {
                let _ = SetWindowPos(
                    h,
                    HWND_TOPMOST,
                    pos.0,
                    pos.1,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            } else {
                // 非置顶时先提至顶层再撤回非置顶，确保悬停展开能盖住当前窗口又不抢焦点
                let _ = SetWindowPos(
                    h,
                    HWND_TOPMOST,
                    pos.0,
                    pos.1,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                let _ = SetWindowPos(
                    h,
                    HWND_NOTOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    } else {
        let _ = win.show();
    }
}

fn move_main_no_activate(win: &WebviewWindow, pos: (i32, i32)) {
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let _ = SetWindowPos(
                hwnd.0 as isize,
                0,
                pos.0,
                pos.1,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    } else {
        let _ = win.set_position(PhysicalPosition::new(pos.0, pos.1));
    }
}

/// 沿屏边轻盈滑入 / 滑出；中途被新操作打断立即让位
fn glide(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    edge: DockEdge,
    home: (i32, i32),
    slide_px: f64,
    opening: bool,
    after: impl FnOnce(&tauri::AppHandle, &WebviewWindow) + Send + 'static,
) {
    let Some(dock) = app.try_state::<ManagedDock>() else {
        return;
    };
    let my_gen = dock.anim_gen.fetch_add(1, Ordering::SeqCst) + 1;
    dock.animating.store(true, Ordering::SeqCst);
    let (gen, animating) = (Arc::clone(&dock.anim_gen), Arc::clone(&dock.animating));
    let (app, win) = (app.clone(), win.clone());
    thread::spawn(move || {
        const STEPS: u32 = 8;
        for step in 1..=STEPS {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            let t = f64::from(step) / f64::from(STEPS);
            let eased = 1.0 - (1.0 - t).powi(3);
            let open_ratio = if opening { eased } else { 1.0 - eased };
            let target = slide_from(edge, home, slide_px, 1.0 - open_ratio);
            let (w, gen_c) = (win.clone(), Arc::clone(&gen));
            let _ = win.run_on_main_thread(move || {
                if gen_c.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                move_main_no_activate(&w, target);
            });
            thread::sleep(Duration::from_millis(12));
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            after(&handle, &win);
            if let Some(dock) = handle.try_state::<ManagedDock>() {
                dock.touch_programmatic();
            }
            animating.store(false, Ordering::SeqCst);
        });
    });
}

/// 在墨痕所在的那块屏上展开清单
pub fn open(app: &tauri::AppHandle, by_mouse: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let (Some(win), Some(dock), Some(state)) = (
            handle.get_webview_window("main"),
            handle.try_state::<ManagedDock>(),
            handle.try_state::<ManagedEdge>(),
        ) else {
            return;
        };
        let edge = match dock.inner.lock() {
            Ok(mut g) if g.retracted && g.edge != DockEdge::None => {
                g.retracted = false;
                g.outside_since = None;
                g.last_programmatic_move = Instant::now();
                g.edge
            }
            _ => {
                hide_mark(&handle);
                return;
            }
        };
        let along = match state.inner.lock() {
            Ok(mut g) => {
                g.await_entry = !by_mouse;
                g.along.unwrap_or(0.5)
            }
            Err(_) => 0.5,
        };
        hide_mark(&handle);

        let all = all_monitor_areas();
        let cursor_pt = cursor_and_lbutton().map(|(x, y, _)| (x, y));
        let area = cursor_pt
            .and_then(|(x, y)| area_under_point(x, y))
            .or_else(|| area_for_window(&win))
            .map(|a| {
                let pt = cursor_pt.unwrap_or_else(|| a.work.center());
                resolve_outer_area(edge, a, &all, pt)
            });
        let Some(area) = area else {
            let _ = win.show();
            return;
        };

        let cur_scale = win.scale_factor().unwrap_or(area.scale).max(0.5);
        let cur_size = win.outer_size().ok();
        let raw_w = cur_size
            .map(|s| ((s.width as f64 / cur_scale) * area.scale).round() as i32)
            .unwrap_or((340.0 * area.scale).round() as i32);
        let raw_h = cur_size
            .map(|s| ((s.height as f64 / cur_scale) * area.scale).round() as i32)
            .unwrap_or((580.0 * area.scale).round() as i32);
        let win_w = raw_w.clamp(300, area.work.width().max(300));
        let win_h = raw_h.clamp(88, area.work.height().max(88));
        if (cur_scale - area.scale).abs() > 0.01 || raw_w > area.work.width() || raw_h > area.work.height() {
            let _ = win.set_size(PhysicalSize::new(win_w as u32, win_h as u32));
        }

        let home_rect = rect_at_edge(edge, &area.work, win_w, win_h, along);
        let home = (home_rect.left, home_rect.top);
        let slide_px = SLIDE_LOGICAL * area.scale;
        let start = slide_from(edge, home, slide_px, 1.0);

        show_main_without_stealing_focus(&win, start, !by_mouse);
        notify_frontend_dock(&win, edge, false);
        glide(&handle, &win, edge, home, slide_px, true, move |_, w| {
            move_main_no_activate(w, home);
        });
    });
}

/// 用快捷键唤出来的：等鼠标进来过一回再谈收起
pub fn hold_open(app: &tauri::AppHandle) {
    if let Some(dock) = app.try_state::<ManagedDock>() {
        dock.hold_open();
    }
    if let Some(state) = app.try_state::<ManagedEdge>() {
        if let Ok(mut g) = state.inner.lock() {
            g.await_entry = true;
        }
    }
}

/// 贴着边、展开着的，收回屏边墨痕；没贴边就什么也不做，返回 false
pub fn tuck(app: &tauri::AppHandle) -> bool {
    let (Some(win), Some(dock)) = (
        app.get_webview_window("main"),
        app.try_state::<ManagedDock>(),
    ) else {
        return false;
    };
    if dock.is_maximized() {
        return false;
    }
    let edge = match dock.inner.lock() {
        Ok(g) if g.enabled && !g.retracted && g.edge != DockEdge::None => g.edge,
        _ => return false,
    };
    let Some(area) = area_for_window(&win) else {
        return false;
    };
    close(app, &win, edge, area);
    true
}

/// 清单缩回屏边，换成屏边墨痕小把手
fn close(app: &tauri::AppHandle, win: &WebviewWindow, edge: DockEdge, area: MonitorArea) {
    if let Some(dock) = app.try_state::<ManagedDock>() {
        if let Ok(mut g) = dock.inner.lock() {
            g.retracted = true;
            g.outside_since = None;
        }
    }
    let Some(frame) = window_rect(win) else {
        return;
    };
    let home = (frame.left, frame.top);
    let slide_px = SLIDE_LOGICAL * area.scale;
    glide(app, win, edge, home, slide_px, false, move |app, w| {
        if let Ok(hwnd) = w.hwnd() {
            unsafe {
                let _ = ShowWindow(hwnd.0 as isize, SW_HIDE);
            }
        } else {
            let _ = w.hide();
        }
        move_main_no_activate(w, home);
        notify_frontend_dock(w, edge, true);
        place_mark(app, edge);
    });
}

fn place_mark(app: &tauri::AppHandle, edge: DockEdge) {
    let along = app
        .try_state::<ManagedEdge>()
        .and_then(|s| s.inner.lock().ok().and_then(|g| g.along))
        .unwrap_or(0.5);
    let all = all_monitor_areas();
    let cursor_pt = cursor_and_lbutton().map(|(x, y, _)| (x, y));
    let area = cursor_pt
        .and_then(|(x, y)| area_under_point(x, y))
        .or_else(|| app.get_webview_window("main").and_then(|w| area_for_window(&w)))
        .map(|a| {
            let pt = cursor_pt.unwrap_or_else(|| a.work.center());
            resolve_outer_area(edge, a, &all, pt)
        });
    if let Some(area) = area {
        show_mark(app, edge, &area, along);
    }
}

fn tick(app: &tauri::AppHandle, persist: &dyn Fn(DockEdge, i32, i32)) {
    let (Some(win), Some(dock), Some(state)) = (
        app.get_webview_window("main"),
        app.try_state::<ManagedDock>(),
        app.try_state::<ManagedEdge>(),
    ) else {
        return;
    };
    if dock.animating.load(Ordering::SeqCst) {
        return;
    }
    if dock.is_maximized() {
        hide_mark(app);
        return;
    }
    let Some((mx, my, lbutton_down)) = cursor_and_lbutton() else {
        return;
    };
    if lbutton_down {
        return;
    }

    let Ok((enabled, edge, retracted, pending_snap, last_move, editing, grace)) =
        dock.inner.lock().map(|g| {
            (
                g.enabled,
                g.edge,
                g.retracted,
                g.pending_snap_check,
                g.last_user_move,
                g.editing_input,
                g.grace_until,
            )
        })
    else {
        return;
    };

    // 1. 收起态：墨痕只在真实外边缘跟随换屏，绝不落到两屏中间接缝；停够 DWELL(130ms) 即展开
    if enabled && retracted && edge != DockEdge::None {
        let Some(cursor_area) = area_under_point(mx, my) else {
            return;
        };
        let all = all_monitor_areas();
        let target_area = resolve_outer_area(edge, cursor_area, &all, (mx, my));
        let mark = state.inner.lock().ok().and_then(|g| g.mark);
        match mark {
            Some(rect) if target_area.work.contains(rect.center().0, rect.center().1, 0) => {
                let pad = (3.0 * target_area.scale).round() as i32;
                let ready = state.inner.lock().map(|mut g| {
                    if !rect.contains(mx, my, pad) {
                        g.touched_since = None;
                        return false;
                    }
                    g.touched_since.get_or_insert_with(Instant::now).elapsed() >= DWELL
                });
                if ready.unwrap_or(false) {
                    open(app, true);
                }
            }
            _ => {
                let along = state
                    .inner
                    .lock()
                    .ok()
                    .and_then(|g| g.along)
                    .unwrap_or(0.5);
                show_mark(app, edge, &target_area, along);
            }
        }
        return;
    }

    // 非收起态下确保墨痕隐藏
    hide_mark(app);
    if !enabled || !win.is_visible().unwrap_or(false) {
        return;
    }

    let Some(area) = area_for_window(&win) else {
        return;
    };
    let Some(frame) = window_rect(&win) else {
        return;
    };
    let all = all_monitor_areas();

    // 2. 拖完松手：仅吸附真实外边缘（左 / 右 / 上），跳过两屏中间共享接缝
    if pending_snap && last_move.elapsed() >= Duration::from_millis(160) {
        let found = detect_snap_edge(&frame, &area, &all);

        if let Ok(mut g) = dock.inner.lock() {
            g.pending_snap_check = false;
            g.edge = found;
            g.outside_since = None;
            g.last_programmatic_move = Instant::now();
        }
        let along_opt = (found != DockEdge::None).then(|| along_of(found, &area.work, &frame));
        if let Ok(mut g) = state.inner.lock() {
            g.along = along_opt;
        }
        if let Some(along) = along_opt {
            let snapped = rect_at_edge(found, &area.work, frame.width(), frame.height(), along);
            move_main_no_activate(&win, (snapped.left, snapped.top));
            dock.touch_programmatic();
            notify_frontend_dock(&win, found, false);
            persist(found, snapped.left, snapped.top);
        } else {
            notify_frontend_dock(&win, DockEdge::None, false);
            persist(DockEdge::None, frame.left, frame.top);
        }
        return;
    }

    if edge == DockEdge::None {
        return;
    }

    // 若因历史配置或新接副屏，当前吸附侧已变成两屏中间接缝，自动解除吸附避免窗口跨屏乱跑
    if is_inner_seam(edge, &area, &all) {
        if let Ok(mut g) = dock.inner.lock() {
            g.edge = DockEdge::None;
            g.retracted = false;
            g.outside_since = None;
        }
        if let Ok(mut g) = state.inner.lock() {
            g.along = None;
        }
        notify_frontend_dock(&win, DockEdge::None, false);
        persist(DockEdge::None, frame.left, frame.top);
        return;
    }

    // 3. 展开态：鼠标挪开一会儿就缩回屏边墨痕；打字、模态弹窗或刚被非鼠标唤醒时不收
    let pad = (6.0 * area.scale).round() as i32;
    let inside = frame.contains(mx, my, pad);
    let is_focused = win.is_focused().unwrap_or(false);
    let awaiting = state
        .inner
        .lock()
        .map(|mut g| {
            g.along.get_or_insert_with(|| along_of(edge, &area.work, &frame));
            if Instant::now() >= grace {
                g.await_entry &= is_focused;
            }
            g.await_entry &= !inside;
            g.await_entry
        })
        .unwrap_or(false);
    let busy = (is_focused && editing) || is_main_modal_busy(&win);

    let leave = dock
        .inner
        .lock()
        .map(|mut g| {
            if inside || busy || awaiting || Instant::now() < grace {
                g.outside_since = None;
                return false;
            }
            let delay = Duration::from_millis(if is_focused { 620 } else { 360 });
            g.outside_since.get_or_insert_with(Instant::now).elapsed() >= delay
        })
        .unwrap_or(false);

    if leave {
        close(app, &win, edge, area);
    }
}

pub fn spawn_watcher<F>(app: tauri::AppHandle, persist: F)
where
    F: Fn(DockEdge, i32, i32) + Send + Sync + 'static,
{
    let persist = Arc::new(persist);
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(80));
        // 没贴边、也没什么要收拾的，就不去打扰主线程
        let idle = match (app.try_state::<ManagedDock>(), app.try_state::<ManagedEdge>()) {
            (Some(dock), Some(state)) => {
                !state.mark_shown.load(Ordering::SeqCst)
                    && dock
                        .inner
                        .lock()
                        .map(|g| g.edge == DockEdge::None && !g.pending_snap_check)
                        .unwrap_or(true)
            }
            _ => true,
        };
        if idle {
            continue;
        }
        let (handle, persist) = (app.clone(), Arc::clone(&persist));
        let _ = app.run_on_main_thread(move || tick(&handle, persist.as_ref()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> WinRect {
        // 右侧副屏：左侧起点 1920，底部留出 48px 任务栏
        WinRect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1032,
        }
    }

    #[test]
    fn panel_and_mark_hug_work_area_edges_without_overflow() {
        let a = area();
        let left = rect_at_edge(DockEdge::Left, &a, 340, 580, 0.5);
        assert_eq!(left.left, 1920);
        assert_eq!(left.right, 2260);

        let right = rect_at_edge(DockEdge::Right, &a, 340, 580, 0.5);
        assert_eq!(right.right, 3840);
        assert_eq!(right.left, 3500);

        let top = rect_at_edge(DockEdge::Top, &a, 340, 580, 0.5);
        assert_eq!(top.top, 0);
        assert_eq!(top.bottom, 580);

        for along in [0.0, 0.02, 0.5, 0.98, 1.0] {
            let r = rect_at_edge(DockEdge::Right, &a, 340, 580, along);
            assert!(r.top >= a.top && r.bottom <= a.bottom);
            let m = rect_at_edge(DockEdge::Right, &a, 22, 140, along);
            assert!(m.top >= a.top && m.bottom <= a.bottom);
            assert_eq!(m.right, a.right);
        }
    }

    #[test]
    fn along_roundtrips_cleanly_on_all_dock_edges() {
        let a = area();
        for edge in [DockEdge::Left, DockEdge::Right, DockEdge::Top] {
            let r = rect_at_edge(edge, &a, 340, 580, 0.6);
            assert!((along_of(edge, &a, &r) - 0.6).abs() < 0.01);
        }
    }

    #[test]
    fn slide_direction_moves_into_docked_edge() {
        assert_eq!(slide_from(DockEdge::Left, (1920, 200), 14.0, 1.0), (1906, 200));
        assert_eq!(slide_from(DockEdge::Right, (3500, 200), 14.0, 1.0), (3514, 200));
        assert_eq!(slide_from(DockEdge::Top, (2400, 0), 14.0, 1.0), (2400, -14));
    }

    #[test]
    fn win32_monitor_query_returns_valid_work_area() {
        let mon = area_under_point(0, 0).expect("primary monitor work area should be readable");
        assert!(mon.work.width() > 300 && mon.work.height() > 200);
        assert!(mon.scale >= 0.75 && mon.scale <= 4.0);
        assert!(!all_monitor_areas().is_empty());
    }

    #[test]
    fn inner_seam_blocks_snap_and_keeps_mark_on_outer_edge() {
        let left_mon = MonitorArea {
            monitor: WinRect { left: 0, top: 0, right: 1920, bottom: 1080 },
            work: WinRect { left: 0, top: 0, right: 1920, bottom: 1032 },
            scale: 1.0,
        };
        let right_mon = MonitorArea {
            monitor: WinRect { left: 1920, top: 0, right: 3840, bottom: 1080 },
            work: WinRect { left: 1920, top: 0, right: 3840, bottom: 1032 },
            scale: 1.0,
        };
        let all = [left_mon, right_mon];

        // 共享中缝（左屏右边、右屏左边）必须识别为内接缝，不吸附
        assert!(is_inner_seam(DockEdge::Right, &left_mon, &all));
        assert!(is_inner_seam(DockEdge::Left, &right_mon, &all));
        assert!(!is_inner_seam(DockEdge::Left, &left_mon, &all));
        assert!(!is_inner_seam(DockEdge::Right, &right_mon, &all));
        assert!(!is_inner_seam(DockEdge::Top, &left_mon, &all));
        assert!(!is_inner_seam(DockEdge::Top, &right_mon, &all));

        // 拖到左屏最右（中缝旁）不吸附；拖到右屏最左（中缝旁）也不吸附
        let near_seam_on_left = WinRect { left: 1575, top: 200, right: 1915, bottom: 780 };
        assert_eq!(detect_snap_edge(&near_seam_on_left, &left_mon, &all), DockEdge::None);
        let near_seam_on_right = WinRect { left: 1925, top: 200, right: 2265, bottom: 780 };
        assert_eq!(detect_snap_edge(&near_seam_on_right, &right_mon, &all), DockEdge::None);

        // 但拖到真正外侧左边 / 右边 / 顶边正常吸附
        let near_outer_left = WinRect { left: 8, top: 200, right: 348, bottom: 780 };
        assert_eq!(detect_snap_edge(&near_outer_left, &left_mon, &all), DockEdge::Left);
        let near_outer_right = WinRect { left: 3494, top: 200, right: 3834, bottom: 780 };
        assert_eq!(detect_snap_edge(&near_outer_right, &right_mon, &all), DockEdge::Right);
        // 在右屏左上角（左侧是中缝，顶侧是外边缘）自动跳过中缝并吸附到顶边
        let seam_top_corner = WinRect { left: 1924, top: 6, right: 2264, bottom: 586 };
        assert_eq!(detect_snap_edge(&seam_top_corner, &right_mon, &all), DockEdge::Top);

        // 墨痕落点：停靠在 Left 时即便鼠标移去右屏，墨痕稳稳留在左屏外侧，绝不跳到中缝
        let resolved_left = resolve_outer_area(DockEdge::Left, right_mon, &all, (2800, 500));
        assert_eq!(resolved_left.monitor, left_mon.monitor);
        // 停靠在 Right 时即便鼠标移去左屏，墨痕稳稳留在右屏外侧
        let resolved_right = resolve_outer_area(DockEdge::Right, left_mon, &all, (500, 500));
        assert_eq!(resolved_right.monitor, right_mon.monitor);
        // 停靠在 Top 时两屏顶边都是外边缘，随鼠标平滑跟到右屏顶边
        let resolved_top = resolve_outer_area(DockEdge::Top, right_mon, &all, (2800, 500));
        assert_eq!(resolved_top.monitor, right_mon.monitor);
    }

    #[test]
    fn stacked_monitors_treat_horizontal_seam_as_inner() {
        let top_mon = MonitorArea {
            monitor: WinRect { left: 0, top: -1080, right: 1920, bottom: 0 },
            work: WinRect { left: 0, top: -1080, right: 1920, bottom: 0 },
            scale: 1.0,
        };
        let bot_mon = MonitorArea {
            monitor: WinRect { left: 0, top: 0, right: 1920, bottom: 1080 },
            work: WinRect { left: 0, top: 0, right: 1920, bottom: 1032 },
            scale: 1.0,
        };
        let all = [top_mon, bot_mon];
        assert!(is_inner_seam(DockEdge::Top, &bot_mon, &all));
        assert!(!is_inner_seam(DockEdge::Top, &top_mon, &all));
        let near_middle_top = WinRect { left: 600, top: 5, right: 940, bottom: 585 };
        assert_eq!(detect_snap_edge(&near_middle_top, &bot_mon, &all), DockEdge::None);
    }
}
