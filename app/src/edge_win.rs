//! Windows：贴边的 TODOT 收成屏边一小道墨痕（与 macOS `edge.rs` 体验一致）。
//! - 拖动主窗口靠近左 / 右 / 上屏边松手自动吸附；展开时主窗口严丝合缝贴齐屏边（抵消 Win11 隐形缩放边，零缝隙）
//! - 收起态仅显示屏边 `mark.html` 墨痕小把手；悬停 160ms 或轻点后展开清单，鼠标仍在抓手上时抓手浮于清单之上并行显示，移入清单后抓手自动隐藏不挡内容
//! - 无论收起态还是鼠标停在抓手上展开态，按住抓手都能直接拖到左、右、上三条外边任意位置，自动跳过两屏共享接缝并记住落点
//! - 墨痕窗口是工具窗、不夺焦点，不占任务栏、不进 Alt+Tab；收起态下现身于屏边，支持即时拖拽与轻点展开
//! - 全程使用 Win32 物理屏幕像素 + `rcWork`（自动避开任务栏）+ Per-Monitor DPI 缩放

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::dock::{notify_frontend_dock, DockEdge, ManagedDock};
use crate::hotkey;

pub const MARK_WINDOW_LABEL: &str = "edge-mark";
const MARK_THICK_LOGICAL: f64 = 14.0;
const MARK_LONG_LOGICAL: f64 = 84.0;
const SNAP_LOGICAL: f64 = 24.0;
/// 按住后挪出这么远才算拖
const DRAG_START_LOGICAL: f64 = 4.0;
/// 拖到屏角附近时，偏向原来那条边一点，免得来回跳
const EDGE_STICK_LOGICAL: f64 = 24.0;
/// 鼠标在墨痕这么近的地方动着时看得勤一些，按下去才接得住
const NEAR_LOGICAL: f64 = 60.0;
/// 鼠标停够这么久才算“碰一下”；多屏之间路过不会误开，展开后抓手仍保留在鼠标下随时可拖
const DWELL: Duration = Duration::from_millis(160);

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

/// 鼠标按在墨痕上了
#[derive(Clone, Copy)]
struct Grip {
    from: (i32, i32),
    /// 按在墨痕的哪一截（0 为上端 / 左端）；几块屏缩放不同，不能记像素
    share: f64,
    moving: bool,
}

#[derive(Default)]
struct EdgeInner {
    /// 停在屏边的哪一截：0 为左 / 上端，1 为右 / 下端
    along: Option<f64>,
    /// 启动后头一回把清单摆到墨痕旁边了没有
    placed: bool,
    /// 墨痕此刻在屏幕上的物理矩形
    mark: Option<WinRect>,
    touched_since: Option<Instant>,
    /// 不是用鼠标碰开的（托盘、提醒、二次启动唤醒），等鼠标进来过一回或失焦后再谈收起
    await_entry: bool,
    grip: Option<Grip>,
    /// 上一回看时左键是不是按着；只有在墨痕上按下的才算拖它
    was_down: bool,
    last_at: Option<(i32, i32)>,
    /// 上一回看时鼠标在墨痕上的位置
    last_over: Option<(i32, i32)>,
    /// 刚拖完，鼠标还压在上面，先挪开一回再谈展开
    just_dropped: bool,
    /// 按下墨痕之前在用的窗口，拖完把键盘还给它
    front_app: isize,
    /// 收起前记录的主窗口客户区物理尺寸与缩放，防止 Win11 Aero Snap 隐藏/移动时偷偷缩回旧高度
    saved_size: Option<(u32, u32, f64)>,
}

#[derive(Default)]
pub struct ManagedEdge {
    inner: Mutex<EdgeInner>,
    mark_shown: Arc<AtomicBool>,
    mark_creating: Arc<AtomicBool>,
    mark_anim_gen: Arc<AtomicU64>,
    near: AtomicBool,
}

impl ManagedEdge {
    /// 上次停在哪一截，这次还在哪儿
    pub fn at(along: Option<f64>) -> Self {
        let state = Self::default();
        if let Ok(mut g) = state.inner.lock() {
            g.along = along;
        }
        state
    }
}

/// 记下贴的边、停在哪一截、清单的位置
type Persist = dyn Fn(DockEdge, Option<f64>, i32, i32);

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
    fn GetSystemMetrics(n_index: i32) -> i32;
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
    fn GetClientRect(hwnd: isize, lp_rect: *mut RECT) -> i32;
    fn ClientToScreen(hwnd: isize, lp_point: *mut POINT) -> i32;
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
    fn IsWindowVisible(hwnd: isize) -> i32;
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

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(u_period: u32) -> u32;
    fn timeEndPeriod(u_period: u32) -> u32;
}

/// 动画期间临时将 Windows 定时器粒度提到 1ms，结束（或被打断）即刻释放，平时零耗电
struct HiResTimer(bool);

impl HiResTimer {
    fn new() -> Self {
        Self(unsafe { timeBeginPeriod(1) == 0 })
    }
}

impl Drop for HiResTimer {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                let _ = timeEndPeriod(1);
            }
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetModuleHandleA(lp_module_name: *const u8) -> isize;
    fn LoadLibraryA(lp_lib_file_name: *const u8) -> isize;
    fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
}

const GWL_EXSTYLE: i32 = -20;
const WS_EX_TRANSPARENT: isize = 0x0000_0020;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const WS_EX_LAYERED: isize = 0x0008_0000;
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

fn primary_mouse_vk() -> i32 {
    unsafe {
        if GetSystemMetrics(23 /* SM_SWAPBUTTON */) != 0 {
            0x02 /* VK_RBUTTON */
        } else {
            0x01 /* VK_LBUTTON */
        }
    }
}

/// 主键这会儿是不是按着
pub fn primary_down() -> bool {
    unsafe { (GetAsyncKeyState(primary_mouse_vk()) as u16 & 0x8000) != 0 }
}

fn cursor_and_lbutton() -> Option<(i32, i32, bool)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) != 0 {
            return Some((pt.x, pt.y, primary_down()));
        }
    }
    None
}

/// 记录主按键状态并返回本次是否为“刚按下”沿（绝不能对 `replace` 短路，否则松手后 `was_down` 会永久卡在 `true`）
fn track_press(was_down: &mut bool, down: bool) -> bool {
    let prev = std::mem::replace(was_down, down);
    down && !prev
}

/// 展开态下抓手的显隐策略：
/// - 鼠标在抓手上 -> 抓手与弹出窗口并行存在（抓手浮在窗口之上，随时可拖）
/// - 鼠标不在抓手上但在窗口上（或正忙/等鼠标进入） -> 隐藏抓手，不遮挡内容
/// - 鼠标既不在抓手上也不在窗口上 -> 保持现状等待窗口收起，避免收起前闪隐再闪现
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExpandedMarkAction {
    Show,
    Hide,
    Keep,
}

fn expanded_mark_action(
    on_mark: bool,
    in_panel: bool,
    busy: bool,
    awaiting: bool,
) -> ExpandedMarkAction {
    if on_mark {
        ExpandedMarkAction::Show
    } else if in_panel || busy || awaiting {
        ExpandedMarkAction::Hide
    } else {
        ExpandedMarkAction::Keep
    }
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

/// 长 `len` 的东西放在 [lo, lo + span] 里：`along` 为 0 顶着这一头，为 1 顶着那一头。
/// 墨痕和清单用同一个比例，所以两样都到得了头，墨痕也总落在清单旁边
fn along_origin(lo: i32, span: i32, len: i32, along: f64) -> i32 {
    lo + ((span - len).max(0) as f64 * along).round() as i32
}

/// 反过来：起点在 `at` 时是多少比例
fn along_share(lo: i32, span: i32, len: i32, at: i32) -> f64 {
    let room = span - len;
    if room <= 0 {
        return 0.5;
    }
    ((at - lo) as f64 / room as f64).clamp(0.0, 1.0)
}

/// 离 `area` 的某条边 `inset` 远，放一个 `w × h` 的物理矩形（Windows y 轴向下，0 为顶/左，1 为底/右）
fn rect_at_edge(edge: DockEdge, area: &WinRect, (w, h): (i32, i32), along: f64, inset: i32) -> WinRect {
    let y = along_origin(area.top, area.height(), h, along);
    let x = along_origin(area.left, area.width(), w, along);
    let (left, top) = match edge {
        DockEdge::Left => (area.left + inset, y),
        DockEdge::Right => (area.right - w - inset, y),
        _ => (x, area.top + inset),
    };
    WinRect {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

fn along_of(edge: DockEdge, area: &WinRect, frame: &WinRect) -> f64 {
    match edge {
        DockEdge::Top => along_share(area.left, area.width(), frame.width(), frame.left),
        _ => along_share(area.top, area.height(), frame.height(), frame.top),
    }
}

fn mark_size(edge: DockEdge, scale: f64) -> (i32, i32) {
    let thick = (MARK_THICK_LOGICAL * scale).round() as i32;
    let long = (MARK_LONG_LOGICAL * scale).round() as i32;
    match edge {
        DockEdge::Top => (long, thick),
        _ => (thick, long),
    }
}

fn mark_rect(edge: DockEdge, area: &MonitorArea, along: f64) -> WinRect {
    rect_at_edge(edge, &area.work, mark_size(edge, area.scale), along, 0)
}

/// Win11 无边框可缩放窗口外框比可见客户区大一圈隐形缩放边 (left, top, right, bottom)
fn window_frame_insets(win: &WebviewWindow) -> (i32, i32, i32, i32) {
    let Ok(hwnd) = win.hwnd() else {
        return (0, 0, 0, 0);
    };
    let h = hwnd.0 as isize;
    unsafe {
        let mut wr = RECT::default();
        let mut cr = RECT::default();
        let mut pt = POINT::default();
        if GetWindowRect(h, &mut wr) != 0
            && GetClientRect(h, &mut cr) != 0
            && ClientToScreen(h, &mut pt) != 0
        {
            let l = (pt.x - wr.left).clamp(0, 24);
            let t = (pt.y - wr.top).clamp(0, 48);
            let r = (wr.right - (pt.x + cr.right)).clamp(0, 24);
            let b = (wr.bottom - (pt.y + cr.bottom)).clamp(0, 24);
            return (l, t, r, b);
        }
    }
    (0, 0, 0, 0)
}

fn padded_work(work: &WinRect, insets: (i32, i32, i32, i32)) -> WinRect {
    WinRect {
        left: work.left - insets.0,
        top: work.top - insets.1,
        right: work.right + insets.2,
        bottom: work.bottom + insets.3,
    }
}

/// 清单展开时严丝合缝贴齐屏边（抵消 Win11 隐形缩放边框，不留空条）
fn panel_home(
    edge: DockEdge,
    area: &MonitorArea,
    size: (i32, i32),
    along: f64,
    insets: (i32, i32, i32, i32),
) -> (i32, i32) {
    let bounds = padded_work(&area.work, insets);
    let r = rect_at_edge(edge, &bounds, size, along, 0);
    (r.left, r.top)
}

/// 墨痕被拖到 `p` 时该贴哪条边、停在哪一截：离哪条边近就贴哪条，两屏中间的接缝不算。
/// 这块屏三面都挨着别的屏就没处贴，返回 None
fn dragged_to(
    p: (i32, i32),
    area: &MonitorArea,
    all: &[MonitorArea],
    now: DockEdge,
    grip_share: f64,
) -> Option<(DockEdge, f64)> {
    let work = &area.work;
    let stick = (EDGE_STICK_LOGICAL * area.scale).round() as i32;
    let far = |edge, d: i32| (edge, if edge == now { d - stick } else { d });
    let edge = [
        far(DockEdge::Left, p.0 - work.left),
        far(DockEdge::Right, work.right - p.0),
        far(DockEdge::Top, p.1 - work.top),
    ]
    .into_iter()
    .filter(|(edge, _)| !is_inner_seam(*edge, area, all))
    .min_by_key(|s| s.1)?
    .0;
    let (w, h) = mark_size(edge, area.scale);
    let held = |len: i32| (len as f64 * grip_share).round() as i32;
    let along = match edge {
        DockEdge::Top => along_share(work.left, work.width(), w, p.0 - held(w)),
        _ => along_share(work.top, work.height(), h, p.1 - held(h)),
    };
    Some((edge, along))
}

/// 弹出缓动：起手干脆、落位轻柔减速
fn ease_out_cubic(t: f64) -> f64 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// 收起缓动：起手不生硬、中段利落收回屏边
fn ease_in_out_cubic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// 沿当前外边缘把整扇面板从屏外抽屉式滑出 / 滑回所需的物理距离
fn drawer_slide_px(edge: DockEdge, outer_size: (i32, i32)) -> f64 {
    match edge {
        DockEdge::Top => f64::from(outer_size.1.max(1)),
        _ => f64::from(outer_size.0.max(1)),
    }
}

/// 根据抽屉行程动态微调动画时长，窄窗利落、宽窗从容自然
fn glide_duration(slide_px: f64, scale: f64, opening: bool) -> Duration {
    let logical = slide_px / scale.max(0.5);
    let ms = if opening {
        (205.0 + logical * 0.08).clamp(215.0, 275.0)
    } else {
        (175.0 + logical * 0.07).clamp(185.0, 235.0)
    };
    Duration::from_millis(ms.round() as u64)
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
            // 抓手仅 14×84 且只在收起态出现：直接可点击、可拖拽（绝不与 80ms 轮询竞态漏点），
            // 同时保持 WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE，不占任务栏也不夺前台焦点
            let ex = get_ex_style(h);
            let next = (ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE)
                & !(WS_EX_APPWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED);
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

fn spawn_create_mark(app: &tauri::AppHandle, edge: DockEdge) {
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    if state.mark_creating.swap(true, Ordering::SeqCst) {
        return;
    }
    let creating = Arc::clone(&state.mark_creating);
    let app_bg = app.clone();
    let (w, h) = match edge {
        DockEdge::Top => (MARK_LONG_LOGICAL, MARK_THICK_LOGICAL),
        _ => (MARK_THICK_LOGICAL, MARK_LONG_LOGICAL),
    };
    thread::spawn(move || {
        let built = WebviewWindowBuilder::new(&app_bg, MARK_WINDOW_LABEL, WebviewUrl::App("mark.html".into()))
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
            .build();

        let app_main = app_bg.clone();
        match built {
            Ok(win) => {
                let _ = app_bg.run_on_main_thread(move || {
                    configure_mark_win32(&win);
                    creating.store(false, Ordering::SeqCst);
                    let active_edge = app_main.try_state::<ManagedDock>().and_then(|d| {
                        if d.is_maximized() {
                            return None;
                        }
                        d.inner.lock().ok().and_then(|g| {
                            if g.enabled && g.retracted && g.edge != DockEdge::None {
                                Some(g.edge)
                            } else {
                                None
                            }
                        })
                    });
                    if let Some(cur_edge) = active_edge {
                        place_mark(&app_main, cur_edge);
                    } else {
                        hide_mark(&app_main);
                    }
                });
            }
            Err(_) => {
                creating.store(false, Ordering::SeqCst);
            }
        }
    });
}

/// 把墨痕摆到该在的地方；已经在那儿就不动它
fn show_mark(app: &tauri::AppHandle, edge: DockEdge, area: &MonitorArea, along: f64) {
    let rect = mark_rect(edge, area, along);
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    if let Ok(mut g) = state.inner.lock() {
        if state.mark_shown.load(Ordering::SeqCst) && g.mark == Some(rect) {
            return;
        }
        g.mark = Some(rect);
        g.touched_since = None;
    }
    state.mark_anim_gen.fetch_add(1, Ordering::SeqCst);
    let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) else {
        spawn_create_mark(app, edge);
        return;
    };
    configure_mark_win32(&win);
    let my_gen = state.mark_anim_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let gen = Arc::clone(&state.mark_anim_gen);
    let home = (rect.left, rect.top);
    let size = (rect.width(), rect.height());
    let slide_px = match edge {
        DockEdge::Top => f64::from(size.1.max(1)),
        _ => f64::from(size.0.max(1)),
    };
    let start = slide_from(edge, home, slide_px, 1.0);
    let start_rect = WinRect {
        left: start.0,
        top: start.1,
        right: start.0 + size.0,
        bottom: start.1 + size.1,
    };
    let _ = win.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
    if let Ok(hwnd) = win.hwnd() {
        put_mark(&win, &start_rect);
        unsafe {
            let _ = ShowWindow(hwnd.0 as isize, SW_SHOWNOACTIVATE);
        }
    } else {
        let _ = win.set_position(PhysicalPosition::new(rect.left, rect.top));
        let _ = win.show();
    }
    state.mark_shown.store(true, Ordering::SeqCst);
    refresh_mark(app, Some(edge));

    let total = Duration::from_millis(150);
    let win_bg = win.clone();
    thread::spawn(move || {
        let _timer = HiResTimer::new();
        let started = Instant::now();
        let pending = Arc::new(AtomicBool::new(false));
        loop {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            if started.elapsed() >= total {
                break;
            }
            if !pending.swap(true, Ordering::SeqCst) {
                let (w, gen_c, done) = (win_bg.clone(), Arc::clone(&gen), Arc::clone(&pending));
                if win_bg
                    .run_on_main_thread(move || {
                        if gen_c.load(Ordering::SeqCst) == my_gen {
                            let t = (started.elapsed().as_secs_f64() / total.as_secs_f64())
                                .clamp(0.0, 1.0);
                            let pos = slide_from(edge, home, slide_px, 1.0 - ease_out_cubic(t));
                            let r = WinRect {
                                left: pos.0,
                                top: pos.1,
                                right: pos.0 + size.0,
                                bottom: pos.1 + size.1,
                            };
                            put_mark(&w, &r);
                        }
                        done.store(false, Ordering::SeqCst);
                    })
                    .is_err()
                {
                    pending.store(false, Ordering::SeqCst);
                    return;
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
        let win_end = win_bg.clone();
        let _ = win_bg.run_on_main_thread(move || {
            if gen.load(Ordering::SeqCst) == my_gen {
                put_mark(&win_end, &rect);
            }
        });
    });
}

fn put_mark(win: &WebviewWindow, rect: &WinRect) {
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let _ = SetWindowPos(
                hwnd.0 as isize,
                HWND_TOPMOST,
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

/// 清单展开时把仍可见的墨痕保持在清单之上（仅抬升 Z 序，不重播入场动画也不夺焦点）
fn raise_mark(app: &tauri::AppHandle) {
    let shown = app
        .try_state::<ManagedEdge>()
        .is_some_and(|s| s.mark_shown.load(Ordering::SeqCst));
    if !shown {
        return;
    }
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let _ = SetWindowPos(
                    hwnd.0 as isize,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

pub fn hide_mark(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    state.mark_anim_gen.fetch_add(1, Ordering::SeqCst);
    let was_shown = state.mark_shown.swap(false, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        if let Ok(hwnd) = win.hwnd() {
            let h = hwnd.0 as isize;
            if was_shown || unsafe { IsWindowVisible(h) != 0 } {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                }
            }
        } else if was_shown {
            let _ = win.hide();
        }
    }
    if let Ok(mut g) = state.inner.lock() {
        g.mark = None;
        g.touched_since = None;
        g.grip = None;
    };
}

/// 鼠标离开抓手进入弹出窗口时，让抓手轻柔滑回屏边再隐藏；中途鼠标移回则立即打断复位
fn hide_mark_smooth(app: &tauri::AppHandle, edge: DockEdge) {
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    let was_shown = state.mark_shown.swap(false, Ordering::SeqCst);
    let start_rect = state.inner.lock().ok().and_then(|mut g| {
        let r = g.mark.take();
        g.touched_since = None;
        g.grip = None;
        r
    });
    if !was_shown {
        return;
    }
    let (Some(win), Some(rect)) = (app.get_webview_window(MARK_WINDOW_LABEL), start_rect) else {
        hide_mark(app);
        return;
    };
    let my_gen = state.mark_anim_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let gen = Arc::clone(&state.mark_anim_gen);
    let slide_px = match edge {
        DockEdge::Top => f64::from(rect.height().max(1)),
        _ => f64::from(rect.width().max(1)),
    };
    let home = (rect.left, rect.top);
    let size = (rect.width(), rect.height());
    let total = Duration::from_millis(120);
    let app_bg = app.clone();
    thread::spawn(move || {
        let _timer = HiResTimer::new();
        let started = Instant::now();
        let pending = Arc::new(AtomicBool::new(false));
        loop {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            if started.elapsed() >= total {
                break;
            }
            if !pending.swap(true, Ordering::SeqCst) {
                let (w, gen_c, done) = (win.clone(), Arc::clone(&gen), Arc::clone(&pending));
                if win
                    .run_on_main_thread(move || {
                        if gen_c.load(Ordering::SeqCst) == my_gen {
                            let t = (started.elapsed().as_secs_f64() / total.as_secs_f64())
                                .clamp(0.0, 1.0);
                            let pos = slide_from(edge, home, slide_px, ease_in_out_cubic(t));
                            let r = WinRect {
                                left: pos.0,
                                top: pos.1,
                                right: pos.0 + size.0,
                                bottom: pos.1 + size.1,
                            };
                            put_mark(&w, &r);
                        }
                        done.store(false, Ordering::SeqCst);
                    })
                    .is_err()
                {
                    pending.store(false, Ordering::SeqCst);
                    return;
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
        let _ = app_bg.run_on_main_thread(move || {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    let _ = ShowWindow(hwnd.0 as isize, SW_HIDE);
                }
            } else {
                let _ = win.hide();
            }
        });
    });
}

/// 前端 `mark.js` 在 `pointerdown` 时立刻锁定抓手，彻底消除 80ms 空闲轮询窗口漏掉快速拖拽或轻点的可能
pub fn begin_mark_drag(app: &tauri::AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(state) = handle.try_state::<ManagedEdge>() else {
            return;
        };
        if !state.mark_shown.load(Ordering::SeqCst) {
            return;
        }
        let Some((x, y, _down)) = cursor_and_lbutton() else {
            return;
        };
        let mark_hwnd = handle
            .get_webview_window(MARK_WINDOW_LABEL)
            .and_then(|w| w.hwnd().ok().map(|h| h.0 as isize))
            .unwrap_or(0);
        if let Ok(mut g) = state.inner.lock() {
            if g.grip.is_some() {
                return;
            }
            let Some(r) = g.mark else {
                return;
            };
            let fg = hotkey::get_foreground_hwnd();
            if fg != 0 && fg != mark_hwnd {
                g.front_app = fg;
            }
            g.touched_since = None;
            g.was_down = true;
            g.last_over = Some((x, y));
            let share = if r.width() > r.height() {
                ((x - r.left) as f64 / r.width().max(1) as f64).clamp(0.0, 1.0)
            } else {
                ((y - r.top) as f64 / r.height().max(1) as f64).clamp(0.0, 1.0)
            };
            g.grip = Some(Grip {
                from: (x, y),
                share,
                moving: false,
            });
            state.near.store(true, Ordering::SeqCst);
        };
    });
}

/// 看着墨痕被按下、拖动、松开。归它管的这一刻返回 true，别的事都先放一放
fn drag_mark(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    dock: &ManagedDock,
    state: &ManagedEdge,
    persist: &Persist,
) -> bool {
    let Some((x, y, down)) = cursor_and_lbutton() else {
        return false;
    };
    let at = (x, y);
    let shown = state.mark_shown.load(Ordering::SeqCst);
    let mark_hwnd = app
        .get_webview_window(MARK_WINDOW_LABEL)
        .and_then(|w| w.hwnd().ok().map(|h| h.0 as isize))
        .unwrap_or(0);
    let Ok(mut g) = state.inner.lock() else {
        return false;
    };
    let pressed_now = track_press(&mut g.was_down, down);
    let mark = g.mark.filter(|_| shown);
    // 墨痕自己的大小就带着这块屏的缩放
    let scale = mark.map_or(1.0, |r| r.width().max(r.height()) as f64 / MARK_LONG_LOGICAL);
    let near = (NEAR_LOGICAL * scale).round() as i32;
    let grab_pad = (2.0 * scale).round() as i32;
    let over = mark.is_some_and(|r| r.contains(x, y, grab_pad));
    let moved = g.last_at.replace(at) != Some(at);
    state.near.store(
        g.grip.is_some()
            || over
            || (moved && mark.is_some_and(|r| r.contains(x, y, near))),
        Ordering::SeqCst,
    );
    g.just_dropped &= over;
    // 按下就甩开时，这一眼鼠标已经不在上面了，按上一眼的位置算
    let from = if over { Some(at) } else { g.last_over };
    g.last_over = over.then_some(at);
    if g.grip.is_none() {
        if let (true, Some(from), Some(r)) = (pressed_now, from, mark) {
            let fg = hotkey::get_foreground_hwnd();
            if fg != 0 && fg != mark_hwnd {
                g.front_app = fg;
            }
            g.touched_since = None;
            let share = if r.width() > r.height() {
                ((from.0 - r.left) as f64 / r.width().max(1) as f64).clamp(0.0, 1.0)
            } else {
                ((from.1 - r.top) as f64 / r.height().max(1) as f64).clamp(0.0, 1.0)
            };
            g.grip = Some(Grip { from, share, moving: false });
        }
    }
    let Some(mut grip) = g.grip else {
        drop(g);
        return false;
    };
    let front_app = g.front_app;

    if !down {
        let was_moving = grip.moving;
        g.grip = None;
        g.just_dropped = was_moving;
        g.touched_since = None;
        drop(g);
        if was_moving {
            settle(app, win, dock, state, persist);
            // 墨痕本来就不夺焦点；万一被网页内核带到了前台，还回去
            let own = win.hwnd().map_or(0, |h| h.0 as isize);
            if front_app != 0 && hotkey::get_foreground_hwnd() != front_app {
                hotkey::restore_foreground_hwnd(front_app, own);
            }
        } else {
            // 轻点抓手（未拖动）立即展开清单，不必等悬停计时
            open(app, true);
        }
        return true;
    }
    if !grip.moving {
        let gone = ((x - grip.from.0) as f64).hypot((y - grip.from.1) as f64);
        if gone < DRAG_START_LOGICAL * scale {
            return true;
        }
        grip.moving = true;
        g.grip = Some(grip);
        drop(g);
        // 清单开着就先收掉，手里只留墨痕
        dock.anim_gen.fetch_add(1, Ordering::SeqCst);
        dock.animating.store(false, Ordering::SeqCst);
        if let Ok(mut d) = dock.inner.lock() {
            d.retracted = true;
            d.outside_since = None;
        }
        hide_main(win);
        hold_look(app, true);
    } else {
        drop(g);
    }

    let now = dock.inner.lock().map_or(DockEdge::None, |d| d.edge);
    let spot = area_under_point(x, y).and_then(|area| {
        let (edge, along) = dragged_to(at, &area, &all_monitor_areas(), now, grip.share)?;
        Some((edge, along, area))
    });
    if let Some((edge, along, area)) = spot {
        if let Ok(mut d) = dock.inner.lock() {
            d.edge = edge;
        }
        let rect = mark_rect(edge, &area, along);
        if let Ok(mut g) = state.inner.lock() {
            g.along = Some(along);
            g.mark = Some(rect);
        }
        state.mark_anim_gen.fetch_add(1, Ordering::SeqCst);
        if let Some(mark_win) = app.get_webview_window(MARK_WINDOW_LABEL) {
            put_mark(&mark_win, &rect);
        }
        if edge != now {
            refresh_mark(app, Some(edge));
        }
    }
    true
}

/// 松手了：记住新地方，藏着的清单也挪到它旁边，下回启动还在这儿
fn settle(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    dock: &ManagedDock,
    state: &ManagedEdge,
    persist: &Persist,
) {
    hold_look(app, false);
    let edge = dock.inner.lock().map_or(DockEdge::None, |d| d.edge);
    let Ok((along, mark, saved_size)) = state
        .inner
        .lock()
        .map(|g| (g.along.unwrap_or(0.5), g.mark, g.saved_size))
    else {
        return;
    };
    // 换到缩放不同的屏时，系统会顺手改一回大小，再摆正一次
    if let (Some(mark_win), Some(rect)) = (app.get_webview_window(MARK_WINDOW_LABEL), mark) {
        put_mark(&mark_win, &rect);
    }
    let Some(area) = area_at_cursor(win, edge) else {
        return;
    };
    dock.animating.store(true, Ordering::SeqCst);
    dock.touch_programmatic();
    let outer_size = restore_main_size(win, &area, saved_size);
    let insets = window_frame_insets(win);
    let home = panel_home(edge, &area, outer_size, along, insets);
    set_main_rect_no_activate(win, home, outer_size);
    dock.animating.store(false, Ordering::SeqCst);
    notify_frontend_dock(win, edge, true);
    persist(edge, Some(along), home.0, home.1);
}

fn hold_look(app: &tauri::AppHandle, on: bool) {
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        let _ = win.eval(&format!("window.__todotHeld && window.__todotHeld({on});"));
    }
}

/// 鼠标那块屏；这条边在那儿是接缝，就换成最近的外侧那块
fn area_at_cursor(win: &WebviewWindow, edge: DockEdge) -> Option<MonitorArea> {
    let cursor = cursor_and_lbutton().map(|(x, y, _)| (x, y));
    let area = cursor
        .and_then(|(x, y)| area_under_point(x, y))
        .or_else(|| area_for_window(win))?;
    let at = cursor.unwrap_or_else(|| area.work.center());
    Some(resolve_outer_area(edge, area, &all_monitor_areas(), at))
}

/// 读取主窗口当前客户区物理尺寸与 DPI 缩放
fn capture_inner_size(win: &WebviewWindow) -> Option<(u32, u32, f64)> {
    let s = win.inner_size().ok()?;
    if s.width < 295 || s.height < 80 {
        return None;
    }
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    Some((s.width, s.height, scale))
}

/// 按记住的尺寸和目标屏缩放稳定恢复主窗口大小，返回调整后的外框物理宽高。
/// 显式按 `saved_size` 还原，避免 Win11 Aero Snap 在隐藏/移动窗口后偷偷缩回旧高度
fn restore_main_size(
    win: &WebviewWindow,
    area: &MonitorArea,
    saved: Option<(u32, u32, f64)>,
) -> (i32, i32) {
    let cur = win.inner_size().ok();
    let (base_w, base_h, base_scale) = saved
        .or_else(|| cur.map(|s| (s.width, s.height, win.scale_factor().unwrap_or(area.scale).max(0.5))))
        .unwrap_or((340, 580, area.scale));
    let ratio = if (area.scale - base_scale).abs() > 0.01 {
        area.scale / base_scale
    } else {
        1.0
    };
    let fit = |len: u32, least: i32, room: i32| {
        ((f64::from(len) * ratio).round() as i32).clamp(least, room.max(least)) as u32
    };
    let want = PhysicalSize::new(
        fit(base_w, 300, area.work.width()),
        fit(base_h, 88, area.work.height()),
    );
    if cur != Some(want) {
        let _ = win.set_size(want);
    }
    let insets = window_frame_insets(win);
    (
        want.width as i32 + insets.0 + insets.2,
        want.height as i32 + insets.1 + insets.3,
    )
}

fn hide_main(win: &WebviewWindow) {
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let _ = ShowWindow(hwnd.0 as isize, SW_HIDE);
        }
    } else {
        let _ = win.hide();
    }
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
        let args = edge
            .map(|e| format!("'{}', false", e.as_str()))
            .unwrap_or_default();
        let _ = win.eval(&format!("window.__todotMark && window.__todotMark({args});"));
    }
}

fn show_main_without_stealing_focus(
    win: &WebviewWindow,
    pos: (i32, i32),
    outer_size: (i32, i32),
    activate: bool,
) {
    crate::apply_windows_no_taskbar(win);
    if activate {
        set_main_rect_no_activate(win, pos, outer_size);
        let _ = win.show();
        let _ = win.unminimize();
        if let Ok(hwnd) = win.hwnd() {
            let h = hwnd.0 as isize;
            unsafe {
                let _ = ShowWindow(h, SW_SHOW);
            }
            set_main_rect_no_activate(win, pos, outer_size);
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
                    outer_size.0,
                    outer_size.1,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            } else {
                // 非置顶时先提至顶层再撤回非置顶，确保悬停展开能盖住当前窗口又不抢焦点
                let _ = SetWindowPos(
                    h,
                    HWND_TOPMOST,
                    pos.0,
                    pos.1,
                    outer_size.0,
                    outer_size.1,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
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

fn set_main_rect_no_activate(win: &WebviewWindow, pos: (i32, i32), outer_size: (i32, i32)) {
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let _ = SetWindowPos(
                hwnd.0 as isize,
                0,
                pos.0,
                pos.1,
                outer_size.0,
                outer_size.1,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    } else {
        let _ = win.set_position(PhysicalPosition::new(pos.0, pos.1));
    }
}

/// 沿屏边抽屉式顺滑滑出 / 滑回：基于真实时钟 + 1ms 动画定时器 + 防积压背压，全程锁定外框尺寸防 Aero Snap 干扰
fn glide(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    edge: DockEdge,
    home: (i32, i32),
    outer_size: (i32, i32),
    slide_px: f64,
    scale: f64,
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
    let total = glide_duration(slide_px, scale, opening);
    thread::spawn(move || {
        let _timer = HiResTimer::new();
        let started = Instant::now();
        let pending = Arc::new(AtomicBool::new(false));
        loop {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            if started.elapsed() >= total {
                break;
            }
            if !pending.swap(true, Ordering::SeqCst) {
                let (w, gen_c, done) = (win.clone(), Arc::clone(&gen), Arc::clone(&pending));
                if win
                    .run_on_main_thread(move || {
                        if gen_c.load(Ordering::SeqCst) == my_gen {
                            let t = (started.elapsed().as_secs_f64() / total.as_secs_f64())
                                .clamp(0.0, 1.0);
                            let open_ratio = if opening {
                                ease_out_cubic(t)
                            } else {
                                1.0 - ease_in_out_cubic(t)
                            };
                            let target = slide_from(edge, home, slide_px, 1.0 - open_ratio);
                            set_main_rect_no_activate(&w, target, outer_size);
                        }
                        done.store(false, Ordering::SeqCst);
                    })
                    .is_err()
                {
                    pending.store(false, Ordering::SeqCst);
                    return;
                }
            }
            thread::sleep(Duration::from_millis(8));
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
            _ => return,
        };
        let (along, saved_size) = match state.inner.lock() {
            Ok(mut g) => {
                g.await_entry = !by_mouse;
                (g.along.unwrap_or(0.5), g.saved_size)
            }
            Err(_) => (0.5, None),
        };
        let Some(area) = area_at_cursor(&win, edge) else {
            let _ = win.show();
            return;
        };
        // 鼠标触发展开时保留抓手与清单并行显示（鼠标移入清单后再隐藏）；快捷键/托盘唤出则先藏起抓手
        if !by_mouse {
            hide_mark(&handle);
        }

        // 先挂起 animating 标志，避免展开恢复尺寸时 WindowEvent::Resized 覆盖用户配置
        dock.animating.store(true, Ordering::SeqCst);
        let outer_size = restore_main_size(&win, &area, saved_size);
        let insets = window_frame_insets(&win);
        let home = panel_home(edge, &area, outer_size, along, insets);
        let slide_px = drawer_slide_px(edge, outer_size);
        let start = slide_from(edge, home, slide_px, 1.0);

        show_main_without_stealing_focus(&win, start, outer_size, !by_mouse);
        if by_mouse {
            raise_mark(&handle);
        }
        notify_frontend_dock(&win, edge, false);
        glide(
            &handle,
            &win,
            edge,
            home,
            outer_size,
            slide_px,
            area.scale,
            true,
            move |app, w| {
                set_main_rect_no_activate(w, home, outer_size);
                if by_mouse {
                    raise_mark(app);
                }
            },
        );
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
    // 藏起前把此刻真实尺寸记牢，下回展开原样还原（绝不受 Win11 Aero Snap 干扰）
    if let (Some(state), Some(sz)) = (app.try_state::<ManagedEdge>(), capture_inner_size(win)) {
        if let Ok(mut g) = state.inner.lock() {
            g.saved_size = Some(sz);
        }
    }
    let outer_size = (frame.width(), frame.height());
    let home = (frame.left, frame.top);
    let slide_px = drawer_slide_px(edge, outer_size);
    glide(
        app,
        win,
        edge,
        home,
        outer_size,
        slide_px,
        area.scale,
        false,
        move |app, w| {
            hide_main(w);
            set_main_rect_no_activate(w, home, outer_size);
            notify_frontend_dock(w, edge, true);
            place_mark(app, edge);
        },
    );
}

fn place_mark(app: &tauri::AppHandle, edge: DockEdge) {
    let along = app
        .try_state::<ManagedEdge>()
        .and_then(|s| s.inner.lock().ok().and_then(|g| g.along))
        .unwrap_or(0.5);
    let area = app
        .get_webview_window("main")
        .and_then(|w| area_at_cursor(&w, edge));
    if let Some(area) = area {
        show_mark(app, edge, &area, along);
    }
}

fn tick(app: &tauri::AppHandle, persist: &Persist) {
    let (Some(win), Some(dock), Some(state)) = (
        app.get_webview_window("main"),
        app.try_state::<ManagedDock>(),
        app.try_state::<ManagedEdge>(),
    ) else {
        return;
    };
    if drag_mark(app, &win, &dock, &state, persist) || dock.animating.load(Ordering::SeqCst) {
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
        // 正拖着清单走，墨痕别留在原地
        if dock.inner.lock().is_ok_and(|g| g.pending_snap_check) {
            hide_mark(app);
        }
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
                let ready = state.inner.lock().map(|mut g| {
                    if g.just_dropped || !rect.contains(mx, my, 0) {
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

    if !enabled || !win.is_visible().unwrap_or(false) {
        hide_mark(app);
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
        // 还在贴边原来的位置上（启动时放回去的），就别重新量，量出来的没有存的准
        let insets = window_frame_insets(&win);
        let bounds = padded_work(&area.work, insets);
        let size = (frame.width(), frame.height());
        let kept = state.inner.lock().ok().and_then(|g| g.along).filter(|a| {
            let home = panel_home(found, &area, size, *a, insets);
            found == edge && (home.0 - frame.left).abs() <= 1 && (home.1 - frame.top).abs() <= 1
        });
        let along = (found != DockEdge::None)
            .then(|| kept.unwrap_or_else(|| along_of(found, &bounds, &frame)));
        let cur_inner = capture_inner_size(&win);
        if let Ok(mut g) = state.inner.lock() {
            g.along = along;
            if found != DockEdge::None {
                g.saved_size = cur_inner;
            }
        }
        let mut spot = (frame.left, frame.top);
        if let Some(along) = along {
            spot = panel_home(found, &area, size, along, insets);
            // 显式提交此刻外框尺寸与位置，清除 Win11 Aero Snap 残留的隐形还原高度
            dock.animating.store(true, Ordering::SeqCst);
            set_main_rect_no_activate(&win, spot, size);
            dock.touch_programmatic();
            dock.animating.store(false, Ordering::SeqCst);
        }
        hide_mark(app);
        notify_frontend_dock(&win, found, false);
        persist(found, along, spot.0, spot.1);
        return;
    }

    if edge == DockEdge::None {
        hide_mark(app);
        return;
    }

    // 若因历史配置或新接副屏，当前吸附侧已变成两屏中间接缝，自动解除吸附避免窗口跨屏乱跑
    if is_inner_seam(edge, &area, &all) {
        hide_mark(app);
        if let Ok(mut g) = dock.inner.lock() {
            g.edge = DockEdge::None;
            g.retracted = false;
            g.outside_since = None;
        }
        if let Ok(mut g) = state.inner.lock() {
            g.along = None;
        }
        notify_frontend_dock(&win, DockEdge::None, false);
        persist(DockEdge::None, None, frame.left, frame.top);
        return;
    }

    // 3. 展开态：清单严丝合缝贴齐屏边；鼠标在抓手上时抓手与清单并行显示，鼠标在清单上且不在抓手上时隐藏抓手
    let insets = window_frame_insets(&win);
    let bounds = padded_work(&area.work, insets);
    let (known, placed) = state
        .inner
        .lock()
        .map(|mut g| (g.along, std::mem::replace(&mut g.placed, true)))
        .unwrap_or((None, true));
    let along = known.unwrap_or_else(|| along_of(edge, &bounds, &frame));
    if known.is_none() || !placed {
        if let Ok(mut g) = state.inner.lock() {
            g.along = Some(along);
            if g.saved_size.is_none() {
                g.saved_size = capture_inner_size(&win);
            }
        }
        dock.touch_programmatic();
        set_main_rect_no_activate(
            &win,
            panel_home(edge, &area, (frame.width(), frame.height()), along, insets),
            (frame.width(), frame.height()),
        );
    } else if let Some(sz) = capture_inner_size(&win) {
        // 展开态若用户手动拉改了窗口大小，同步更新记住的尺寸
        if let Ok(mut g) = state.inner.lock() {
            g.saved_size = Some(sz);
        }
    }

    // 鼠标在抓手上：抓手浮在清单之上并行显示；离开抓手进入清单：立刻隐藏抓手；都离开后延迟收起清单只留抓手
    let pad = (6.0 * area.scale).round() as i32;
    let in_panel = frame.contains(mx, my, pad);
    let viewer_open = crate::viewer::is_open(app);
    let mark_box = mark_rect(edge, &area, along);
    let mark_pad = if state.mark_shown.load(Ordering::SeqCst) {
        (2.0 * area.scale).round() as i32
    } else {
        0
    };
    let on_mark = !viewer_open && mark_box.contains(mx, my, mark_pad);
    let inside = in_panel || on_mark;
    let is_focused = win.is_focused().unwrap_or(false);
    let awaiting = state
        .inner
        .lock()
        .map(|mut g| {
            if Instant::now() >= grace {
                g.await_entry &= is_focused;
            }
            g.await_entry &= !inside;
            g.await_entry
        })
        .unwrap_or(false);
    let busy = (is_focused && editing) || is_main_modal_busy(&win) || viewer_open;

    match expanded_mark_action(on_mark, in_panel, busy, awaiting) {
        ExpandedMarkAction::Show => show_mark(app, edge, &area, along),
        ExpandedMarkAction::Hide => {
            if viewer_open {
                hide_mark(app);
            } else {
                hide_mark_smooth(app, edge);
            }
        }
        ExpandedMarkAction::Keep => {}
    }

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
    F: Fn(DockEdge, Option<f64>, i32, i32) + Send + Sync + 'static,
{
    let persist = Arc::new(persist);
    let waiting = Arc::new(AtomicBool::new(false));
    thread::spawn(move || loop {
        let near = app
            .try_state::<ManagedEdge>()
            .is_some_and(|s| s.near.load(Ordering::SeqCst));
        thread::sleep(Duration::from_millis(if near { 16 } else { 80 }));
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
        // 主线程正忙、上一回还没轮到，就别再往后排
        if waiting.swap(true, Ordering::SeqCst) {
            continue;
        }
        let (handle, persist, done) = (app.clone(), Arc::clone(&persist), Arc::clone(&waiting));
        if app
            .run_on_main_thread(move || {
                tick(&handle, persist.as_ref());
                done.store(false, Ordering::SeqCst);
            })
            .is_err()
        {
            waiting.store(false, Ordering::SeqCst);
        }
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
        let left = rect_at_edge(DockEdge::Left, &a, (340, 580), 0.5, 0);
        assert_eq!(left.left, 1920);
        assert_eq!(left.right, 2260);

        let right = rect_at_edge(DockEdge::Right, &a, (340, 580), 0.5, 0);
        assert_eq!(right.right, 3840);
        assert_eq!(right.left, 3500);

        let top = rect_at_edge(DockEdge::Top, &a, (340, 580), 0.5, 0);
        assert_eq!(top.top, 0);
        assert_eq!(top.bottom, 580);

        for along in [0.0, 0.02, 0.5, 0.98, 1.0] {
            let r = rect_at_edge(DockEdge::Right, &a, (340, 580), along, 0);
            assert!(r.top >= a.top && r.bottom <= a.bottom);
            let m = rect_at_edge(DockEdge::Right, &a, (22, 140), along, 0);
            assert!(m.top >= a.top && m.bottom <= a.bottom);
            assert_eq!(m.right, a.right);
        }
    }

    #[test]
    fn along_roundtrips_cleanly_on_all_dock_edges() {
        let a = area();
        for edge in [DockEdge::Left, DockEdge::Right, DockEdge::Top] {
            let r = rect_at_edge(edge, &a, (340, 580), 0.6, 18);
            assert!((along_of(edge, &a, &r) - 0.6).abs() < 0.01);
        }
    }

    fn side_by_side() -> [MonitorArea; 2] {
        // 右边那块放大到 150%
        [(0, 1.0), (1920, 1.5)].map(|(left, scale)| MonitorArea {
            monitor: WinRect { left, top: 0, right: left + 1920, bottom: 1080 },
            work: WinRect { left, top: 0, right: left + 1920, bottom: 1032 },
            scale,
        })
    }

    #[test]
    fn mark_reaches_both_ends_and_panel_sits_flush_to_edge() {
        let area = side_by_side()[1];
        let insets = (8, 0, 8, 8);
        for along in [0.0, 0.02, 0.5, 1.0] {
            let mark = mark_rect(DockEdge::Right, &area, along);
            let panel = panel_home(DockEdge::Right, &area, (510, 870), along, insets);
            // 可见右边缘 = outer_left + outer_width - right_inset，应与工作区右边缘严丝合缝
            assert_eq!(panel.0 + 510 - insets.2, area.work.right);
            assert!(mark.top >= panel.1 + insets.1 && mark.bottom <= panel.1 + 870 - insets.3);
        }
        let left_panel = panel_home(DockEdge::Left, &side_by_side()[0], (340, 580), 0.5, insets);
        assert_eq!(left_panel.0 + insets.0, 0);
        assert_eq!(mark_rect(DockEdge::Right, &area, 0.0).top, 0);
        assert_eq!(mark_rect(DockEdge::Right, &area, 1.0).bottom, 1032);
    }

    #[test]
    fn dragged_mark_follows_the_pointer_and_skips_the_seam() {
        let all = side_by_side();
        let at = |x, y, screen: usize, now| dragged_to((x, y), &all[screen], &all, now, 0.5).unwrap();
        // 顺着外侧拖：按住的那一点始终在鼠标底下，两块屏缩放不同也一样
        for (screen, x, edge) in [(0, 6, DockEdge::Left), (1, 3834, DockEdge::Right)] {
            let (found, along) = at(x, 400, screen, edge);
            assert_eq!(found, edge);
            let mark = mark_rect(edge, &all[screen], along);
            assert!((mark.top + mark.height() / 2 - 400).abs() <= 1);
        }
        // 中间那条接缝不贴，落到顶上
        assert_eq!(at(1930, 400, 1, DockEdge::Right).0, DockEdge::Top);
        assert_eq!(at(1910, 400, 0, DockEdge::Left).0, DockEdge::Top);
        // 屏角附近不来回跳，拖过头停在两端
        assert_eq!(at(3830, 6, 1, DockEdge::Right).0, DockEdge::Right);
        assert_eq!(at(3830, 6, 1, DockEdge::Top).0, DockEdge::Top);
        assert_eq!(at(3838, 1075, 1, DockEdge::Right).1, 1.0);
    }

    #[test]
    fn slide_direction_moves_into_docked_edge() {
        assert_eq!(slide_from(DockEdge::Left, (1920, 200), 340.0, 1.0), (1580, 200));
        assert_eq!(slide_from(DockEdge::Right, (3500, 200), 340.0, 1.0), (3840, 200));
        assert_eq!(slide_from(DockEdge::Top, (2400, 0), 580.0, 1.0), (2400, -580));
        assert_eq!(drawer_slide_px(DockEdge::Left, (356, 588)), 356.0);
        assert_eq!(drawer_slide_px(DockEdge::Top, (356, 588)), 588.0);
        assert!((ease_out_cubic(0.0) - 0.0).abs() < 1e-6);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);
        assert!(ease_out_cubic(0.5) > 0.8);
        assert!((ease_in_out_cubic(0.0) - 0.0).abs() < 1e-6);
        assert!((ease_in_out_cubic(0.5) - 0.5).abs() < 1e-6);
        assert!((ease_in_out_cubic(1.0) - 1.0).abs() < 1e-6);
        assert!(glide_duration(340.0, 1.0, true) >= Duration::from_millis(215));
        assert!(glide_duration(960.0, 1.0, false) <= Duration::from_millis(235));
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
    fn expanded_mark_parallel_visibility_rules() {
        // 鼠标在抓手上：无论是否同时在窗口框内，抓手与弹出窗口并行存在
        assert_eq!(
            expanded_mark_action(true, true, false, false),
            ExpandedMarkAction::Show
        );
        assert_eq!(
            expanded_mark_action(true, false, false, false),
            ExpandedMarkAction::Show
        );
        // 鼠标离开抓手落在窗口内：抓手隐藏，不遮挡清单内容
        assert_eq!(
            expanded_mark_action(false, true, false, false),
            ExpandedMarkAction::Hide
        );
        // 快捷键刚唤出或正在编辑/弹窗且鼠标不在抓手上：抓手隐藏
        assert_eq!(
            expanded_mark_action(false, false, true, false),
            ExpandedMarkAction::Hide
        );
        assert_eq!(
            expanded_mark_action(false, false, false, true),
            ExpandedMarkAction::Hide
        );
        // 鼠标既不在抓手也不在窗口（等待 360ms 自动收起）：保持现状不闪隐再闪现
        assert_eq!(
            expanded_mark_action(false, false, false, false),
            ExpandedMarkAction::Keep
        );
    }

    #[test]
    fn track_press_resets_on_release_for_repeated_drags() {
        let mut was_down = false;
        // 首次按下触发一次，按住期间不重复触发
        assert!(!track_press(&mut was_down, false));
        assert!(track_press(&mut was_down, true));
        assert!(was_down);
        assert!(!track_press(&mut was_down, true));
        // 松手必须清回 false，后续再次按下才能重新触发抓手拖拽
        assert!(!track_press(&mut was_down, false));
        assert!(!was_down);
        assert!(track_press(&mut was_down, true));
        assert!(!track_press(&mut was_down, true));
        assert!(!track_press(&mut was_down, false));
        assert!(track_press(&mut was_down, true));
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
