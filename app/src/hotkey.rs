//! 跨平台原生全局快捷键管理（零额外第三方 crate 依赖）
//! - Windows: 使用独立消息线程 + Win32 RegisterHotKey / UnregisterHotKey，0% CPU 空闲阻塞，
//!            并支持切回原前台窗口（用于快速输入后按 Esc 无缝返回原软件）
//! - macOS:   使用 Carbon RegisterEventHotKey 挂接主应用事件循环（无需辅助功能权限）

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

pub const DEFAULT_HOTKEY: &str = "Ctrl+Space";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: String,
    pub canonical: String,
}

/// 校验并规范化快捷键字符串（例如 "alt+t" -> "Alt+T"）
pub fn parse_hotkey(raw: &str) -> Result<ParsedHotkey, String> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key_opt: Option<String> = None;

    for part in raw.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" | "opt" => alt = true,
            "shift" => shift = true,
            "meta" | "cmd" | "command" | "win" | "super" => super_key = true,
            _ => {
                if key_opt.is_some() {
                    return Err("快捷键只能包含一个主键".to_string());
                }
                let norm = normalize_key_token(part)
                    .ok_or_else(|| format!("不支持的按键: {}", part))?;
                key_opt = Some(norm);
            }
        }
    }

    let key = key_opt.ok_or_else(|| "请包含一个有效主键（如 T、Space、F8）".to_string())?;
    let has_mod = ctrl || alt || shift || super_key;
    let is_fn = is_function_key(&key);
    if !has_mod && !is_fn {
        return Err("普通按键需搭配 Ctrl / Alt / Shift 修饰键使用".to_string());
    }

    let mut tokens: Vec<&str> = Vec::new();
    if ctrl {
        tokens.push("Ctrl");
    }
    if alt {
        tokens.push("Alt");
    }
    if shift {
        tokens.push("Shift");
    }
    if super_key {
        tokens.push("Super");
    }
    tokens.push(&key);
    let canonical = tokens.join("+");

    Ok(ParsedHotkey {
        ctrl,
        alt,
        shift,
        super_key,
        key,
        canonical,
    })
}

fn is_function_key(k: &str) -> bool {
    if let Some(rest) = k.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            return (1..=12).contains(&n);
        }
    }
    false
}

fn normalize_key_token(token: &str) -> Option<String> {
    let t = token.trim();
    if t.len() == 1 {
        let ch = t.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(ch.to_ascii_uppercase().to_string());
        }
        if ch.is_ascii_digit() {
            return Some(ch.to_string());
        }
        return match ch {
            '`' | '~' => Some("Backquote".to_string()),
            '-' => Some("Minus".to_string()),
            '=' => Some("Equal".to_string()),
            '[' => Some("BracketLeft".to_string()),
            ']' => Some("BracketRight".to_string()),
            '\\' => Some("Backslash".to_string()),
            ';' => Some("Semicolon".to_string()),
            '\'' => Some("Quote".to_string()),
            ',' => Some("Comma".to_string()),
            '.' => Some("Period".to_string()),
            '/' => Some("Slash".to_string()),
            _ => None,
        };
    }

    let upper = t.to_ascii_uppercase();
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(format!("F{}", n));
            }
        }
    }

    match upper.as_str() {
        "SPACE" | "SPACEBAR" => Some("Space".to_string()),
        "TAB" => Some("Tab".to_string()),
        "ENTER" | "RETURN" => Some("Enter".to_string()),
        "BACKQUOTE" => Some("Backquote".to_string()),
        "MINUS" => Some("Minus".to_string()),
        "EQUAL" => Some("Equal".to_string()),
        "BRACKETLEFT" => Some("BracketLeft".to_string()),
        "BRACKETRIGHT" => Some("BracketRight".to_string()),
        "BACKSLASH" => Some("Backslash".to_string()),
        "SEMICOLON" => Some("Semicolon".to_string()),
        "QUOTE" => Some("Quote".to_string()),
        "COMMA" => Some("Comma".to_string()),
        "PERIOD" => Some("Period".to_string()),
        "SLASH" => Some("Slash".to_string()),
        "INSERT" => Some("Insert".to_string()),
        "DELETE" => Some("Delete".to_string()),
        "HOME" => Some("Home".to_string()),
        "END" => Some("End".to_string()),
        "PAGEUP" => Some("PageUp".to_string()),
        "PAGEDOWN" => Some("PageDown".to_string()),
        "UP" | "ARROWUP" => Some("Up".to_string()),
        "DOWN" | "ARROWDOWN" => Some("Down".to_string()),
        "LEFT" | "ARROWLEFT" => Some("Left".to_string()),
        "RIGHT" | "ARROWRIGHT" => Some("Right".to_string()),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use super::{parse_hotkey, ParsedHotkey};
    use crate::models::HotkeyStatus;

    const WM_HOTKEY: u32 = 0x0312;
    const WM_APP_REBIND: u32 = 0x8001;
    const HOTKEY_ID: i32 = 0x5444; // "TD"

    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    const SW_RESTORE: i32 = 9;

    #[repr(C)]
    #[derive(Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MSG {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: POINT,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
        fn PeekMessageW(
            lp_msg: *mut MSG,
            hwnd: isize,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
            w_remove_msg: u32,
        ) -> i32;
        fn GetMessageW(
            lp_msg: *mut MSG,
            hwnd: isize,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
        fn PostThreadMessageW(
            id_thread: u32,
            msg: u32,
            w_param: usize,
            l_param: isize,
        ) -> i32;
        fn GetForegroundWindow() -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn BringWindowToTop(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetLastError() -> u32;
    }

    fn key_to_vk(key: &str) -> Option<u32> {
        if key.len() == 1 {
            let b = key.as_bytes()[0];
            if b.is_ascii_uppercase() || b.is_ascii_digit() {
                return Some(b as u32);
            }
        }
        if let Some(rest) = key.strip_prefix('F') {
            if let Ok(n) = rest.parse::<u32>() {
                if (1..=12).contains(&n) {
                    return Some(0x70 + (n - 1)); // VK_F1..VK_F12
                }
            }
        }
        match key {
            "Space" => Some(0x20),
            "Tab" => Some(0x09),
            "Enter" => Some(0x0D),
            "Backquote" => Some(0xC0),    // VK_OEM_3
            "Minus" => Some(0xBD),        // VK_OEM_MINUS
            "Equal" => Some(0xBB),        // VK_OEM_PLUS
            "BracketLeft" => Some(0xDB),  // VK_OEM_4
            "BracketRight" => Some(0xDD), // VK_OEM_6
            "Backslash" => Some(0xDC),    // VK_OEM_5
            "Semicolon" => Some(0xBA),    // VK_OEM_1
            "Quote" => Some(0xDE),        // VK_OEM_7
            "Comma" => Some(0xBC),        // VK_OEM_COMMA
            "Period" => Some(0xBE),       // VK_OEM_PERIOD
            "Slash" => Some(0xBF),        // VK_OEM_2
            "Insert" => Some(0x2D),
            "Delete" => Some(0x2E),
            "Home" => Some(0x24),
            "End" => Some(0x23),
            "PageUp" => Some(0x21),
            "PageDown" => Some(0x22),
            "Up" => Some(0x26),
            "Down" => Some(0x28),
            "Left" => Some(0x25),
            "Right" => Some(0x27),
            _ => None,
        }
    }

    fn mods_to_win(p: &ParsedHotkey) -> u32 {
        let mut m = MOD_NOREPEAT;
        if p.alt {
            m |= MOD_ALT;
        }
        if p.ctrl {
            m |= MOD_CONTROL;
        }
        if p.shift {
            m |= MOD_SHIFT;
        }
        if p.super_key {
            m |= MOD_WIN;
        }
        m
    }

    struct RebindReq {
        enabled: bool,
        parsed: Option<ParsedHotkey>,
        reply: mpsc::Sender<Result<bool, String>>,
    }

    pub struct NativeHotkeyManager {
        thread_id: u32,
        pending: Arc<Mutex<Option<RebindReq>>>,
        status: Arc<Mutex<HotkeyStatus>>,
    }

    impl NativeHotkeyManager {
        pub fn start<F>(enabled: bool, shortcut: &str, on_trigger: F) -> Self
        where
            F: Fn() + Send + Sync + 'static,
        {
            let pending: Arc<Mutex<Option<RebindReq>>> = Arc::new(Mutex::new(None));
            let pending_bg = Arc::clone(&pending);
            let (tid_tx, tid_rx) = mpsc::channel::<u32>();

            thread::spawn(move || {
                unsafe {
                    // 强制建立当前线程消息队列，确保 PostThreadMessageW 立即可达
                    let mut msg = MSG::default();
                    let _ = PeekMessageW(&mut msg, 0, 0, 0, 0);
                    let tid = GetCurrentThreadId();
                    let _ = tid_tx.send(tid);

                    let mut registered = false;
                    let mut active_mods: u32 = 0;
                    let mut active_vk: u32 = 0;
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        if msg.message == WM_HOTKEY && msg.w_param == HOTKEY_ID as usize {
                            on_trigger();
                        } else if msg.message == WM_APP_REBIND {
                            let req_opt = pending_bg.lock().ok().and_then(|mut g| g.take());
                            if let Some(req) = req_opt {
                                let prev = if registered {
                                    let _ = UnregisterHotKey(0, HOTKEY_ID);
                                    registered = false;
                                    Some((active_mods, active_vk))
                                } else {
                                    None
                                };
                                let res = if !req.enabled {
                                    Ok(false)
                                } else if let Some(parsed) = req.parsed {
                                    match key_to_vk(&parsed.key) {
                                        Some(vk) => {
                                            let mods = mods_to_win(&parsed);
                                            if RegisterHotKey(0, HOTKEY_ID, mods, vk) != 0 {
                                                registered = true;
                                                active_mods = mods;
                                                active_vk = vk;
                                                Ok(true)
                                            } else {
                                                let code = GetLastError();
                                                // 注册新快捷键失败时自动回滚恢复旧快捷键
                                                if let Some((pm, pvk)) = prev {
                                                    if RegisterHotKey(0, HOTKEY_ID, pm, pvk) != 0 {
                                                        registered = true;
                                                        active_mods = pm;
                                                        active_vk = pvk;
                                                    }
                                                }
                                                if code == 1409 {
                                                    Err(format!(
                                                        "快捷键 {} 已被其他程序占用，请换一个组合",
                                                        parsed.canonical
                                                    ))
                                                } else {
                                                    Err(format!(
                                                        "注册快捷键 {} 失败 (错误码 {})",
                                                        parsed.canonical, code
                                                    ))
                                                }
                                            }
                                        }
                                        None => {
                                            if let Some((pm, pvk)) = prev {
                                                if RegisterHotKey(0, HOTKEY_ID, pm, pvk) != 0 {
                                                    registered = true;
                                                    active_mods = pm;
                                                    active_vk = pvk;
                                                }
                                            }
                                            Err(format!("不支持的按键: {}", parsed.key))
                                        }
                                    }
                                } else {
                                    Ok(false)
                                };
                                let _ = req.reply.send(res);
                            }
                        }
                    }

                    if registered {
                        let _ = UnregisterHotKey(0, HOTKEY_ID);
                    }
                }
            });

            let thread_id = tid_rx.recv().unwrap_or(0);
            let mgr = Self {
                thread_id,
                pending,
                status: Arc::new(Mutex::new(HotkeyStatus {
                    enabled,
                    shortcut: shortcut.to_string(),
                    active: false,
                    error: None,
                })),
            };
            let _ = mgr.apply(enabled, shortcut);
            mgr
        }

        pub fn apply(&self, enabled: bool, shortcut: &str) -> Result<HotkeyStatus, String> {
            let trimmed = shortcut.trim();
            let parsed = if trimmed.is_empty() {
                None
            } else {
                Some(parse_hotkey(trimmed)?)
            };
            let canonical = parsed
                .as_ref()
                .map(|p| p.canonical.clone())
                .unwrap_or_else(|| super::DEFAULT_HOTKEY.to_string());

            if self.thread_id == 0 {
                return Err("快捷键监听线程未就绪".to_string());
            }

            let (tx, rx) = mpsc::channel();
            {
                let mut g = self
                    .pending
                    .lock()
                    .map_err(|_| "快捷键状态锁异常".to_string())?;
                *g = Some(RebindReq {
                    enabled,
                    parsed: if enabled { parsed } else { None },
                    reply: tx,
                });
            }

            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_APP_REBIND, 0, 0);
            }

            let outcome = rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .map_err(|_| "更新全局快捷键超时".to_string())?;

            match outcome {
                Ok(active) => {
                    let st = HotkeyStatus {
                        enabled,
                        shortcut: canonical,
                        active,
                        error: None,
                    };
                    if let Ok(mut g) = self.status.lock() {
                        *g = st.clone();
                    }
                    Ok(st)
                }
                Err(err_msg) => {
                    // 仅当之前没有任何生效快捷键（如启动阶段首次失败）时才更新错误状态；
                    // 若已有生效旧快捷键，后台已回滚保留旧快捷键，不覆盖 active=true 的旧状态
                    if let Ok(mut g) = self.status.lock() {
                        if !g.active {
                            *g = HotkeyStatus {
                                enabled,
                                shortcut: canonical,
                                active: false,
                                error: Some(err_msg.clone()),
                            };
                        }
                    }
                    Err(err_msg)
                }
            }
        }

        pub fn status(&self) -> HotkeyStatus {
            self.status
                .lock()
                .map(|g| g.clone())
                .unwrap_or(HotkeyStatus {
                    enabled: false,
                    shortcut: super::DEFAULT_HOTKEY.to_string(),
                    active: false,
                    error: Some("无法读取快捷键状态".to_string()),
                })
        }
    }

    pub fn get_foreground_hwnd() -> isize {
        unsafe { GetForegroundWindow() }
    }

    pub fn force_foreground_hwnd(target_hwnd: isize) {
        if target_hwnd == 0 {
            return;
        }
        unsafe {
            if IsIconic(target_hwnd) != 0 {
                let _ = ShowWindow(target_hwnd, SW_RESTORE);
            }
            if SetForegroundWindow(target_hwnd) != 0 {
                return;
            }
            let fg = GetForegroundWindow();
            if fg == 0 || fg == target_hwnd {
                let _ = BringWindowToTop(target_hwnd);
                let _ = SetForegroundWindow(target_hwnd);
                return;
            }
            let fg_tid = GetWindowThreadProcessId(fg, ptr::null_mut());
            let my_tid = GetCurrentThreadId();
            if fg_tid != 0 && fg_tid != my_tid {
                let attached = AttachThreadInput(fg_tid, my_tid, 1) != 0;
                let _ = BringWindowToTop(target_hwnd);
                let _ = SetForegroundWindow(target_hwnd);
                if attached {
                    let _ = AttachThreadInput(fg_tid, my_tid, 0);
                }
            }
        }
    }

    pub fn restore_foreground_hwnd(prev_hwnd: isize, self_hwnd: isize) {
        if prev_hwnd == 0 || prev_hwnd == self_hwnd {
            return;
        }
        unsafe {
            if IsWindow(prev_hwnd) != 0 {
                let _ = SetForegroundWindow(prev_hwnd);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Arc, Mutex, OnceLock};

    use super::{parse_hotkey, ParsedHotkey};
    use crate::models::HotkeyStatus;

    const K_EVENT_CLASS_KEYBOARD: u32 = 0x6b65_7962; // 'keyb'
    const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
    const HOTKEY_SIGNATURE: u32 = 0x5444_4F54; // 'TDOT'

    const CMD_KEY: u32 = 1 << 8;
    const SHIFT_KEY: u32 = 1 << 9;
    const OPTION_KEY: u32 = 1 << 11;
    const CONTROL_KEY: u32 = 1 << 12;

    #[repr(C)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }

    #[repr(C)]
    struct EventHotKeyID {
        signature: u32,
        id: u32,
    }

    type EventHandlerFn =
        extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(
            in_target: *mut c_void,
            in_handler: EventHandlerFn,
            in_num_types: u32,
            in_list: *const EventTypeSpec,
            in_user_data: *mut c_void,
            out_ref: *mut *mut c_void,
        ) -> i32;
        fn RegisterEventHotKey(
            in_hot_key_code: u32,
            in_hot_key_modifiers: u32,
            in_hot_key_id: EventHotKeyID,
            in_target: *mut c_void,
            in_options: u32,
            out_ref: *mut *mut c_void,
        ) -> i32;
        fn UnregisterEventHotKey(in_hot_key: *mut c_void) -> i32;
    }

    static MAC_CALLBACK: OnceLock<Arc<dyn Fn() + Send + Sync>> = OnceLock::new();

    extern "C" fn carbon_hotkey_handler(
        _next_handler: *mut c_void,
        _event: *mut c_void,
        _user_data: *mut c_void,
    ) -> i32 {
        if let Some(cb) = MAC_CALLBACK.get() {
            cb();
        }
        0
    }

    fn key_to_mac_keycode(key: &str) -> Option<u32> {
        match key {
            "A" => Some(0x00),
            "S" => Some(0x01),
            "D" => Some(0x02),
            "F" => Some(0x03),
            "H" => Some(0x04),
            "G" => Some(0x05),
            "Z" => Some(0x06),
            "X" => Some(0x07),
            "C" => Some(0x08),
            "V" => Some(0x09),
            "B" => Some(0x0B),
            "Q" => Some(0x0C),
            "W" => Some(0x0D),
            "E" => Some(0x0E),
            "R" => Some(0x0F),
            "Y" => Some(0x10),
            "T" => Some(0x11),
            "1" => Some(0x12),
            "2" => Some(0x13),
            "3" => Some(0x14),
            "4" => Some(0x15),
            "6" => Some(0x16),
            "5" => Some(0x17),
            "Equal" => Some(0x18),
            "9" => Some(0x19),
            "7" => Some(0x1A),
            "Minus" => Some(0x1B),
            "8" => Some(0x1C),
            "0" => Some(0x1D),
            "BracketRight" => Some(0x1E),
            "O" => Some(0x1F),
            "U" => Some(0x20),
            "BracketLeft" => Some(0x21),
            "I" => Some(0x22),
            "P" => Some(0x23),
            "Enter" => Some(0x24),
            "L" => Some(0x25),
            "J" => Some(0x26),
            "Quote" => Some(0x27),
            "K" => Some(0x28),
            "Semicolon" => Some(0x29),
            "Backslash" => Some(0x2A),
            "Comma" => Some(0x2B),
            "Slash" => Some(0x2C),
            "N" => Some(0x2D),
            "M" => Some(0x2E),
            "Period" => Some(0x2F),
            "Tab" => Some(0x30),
            "Space" => Some(0x31),
            "Backquote" => Some(0x32),
            "F1" => Some(0x7A),
            "F2" => Some(0x78),
            "F3" => Some(0x63),
            "F4" => Some(0x76),
            "F5" => Some(0x60),
            "F6" => Some(0x61),
            "F7" => Some(0x62),
            "F8" => Some(0x64),
            "F9" => Some(0x65),
            "F10" => Some(0x6D),
            "F11" => Some(0x67),
            "F12" => Some(0x6F),
            "Left" => Some(0x7B),
            "Right" => Some(0x7C),
            "Down" => Some(0x7D),
            "Up" => Some(0x7E),
            _ => None,
        }
    }

    fn mods_to_mac(p: &ParsedHotkey) -> u32 {
        let mut m = 0u32;
        if p.ctrl {
            m |= CONTROL_KEY;
        }
        if p.alt {
            m |= OPTION_KEY;
        }
        if p.shift {
            m |= SHIFT_KEY;
        }
        if p.super_key {
            m |= CMD_KEY;
        }
        m
    }

    pub struct NativeHotkeyManager {
        hotkey_ref: Mutex<usize>,
        status: Arc<Mutex<HotkeyStatus>>,
    }

    impl NativeHotkeyManager {
        pub fn start<F>(enabled: bool, shortcut: &str, on_trigger: F) -> Self
        where
            F: Fn() + Send + Sync + 'static,
        {
            let _ = MAC_CALLBACK.set(Arc::new(on_trigger));
            unsafe {
                let spec = EventTypeSpec {
                    event_class: K_EVENT_CLASS_KEYBOARD,
                    event_kind: K_EVENT_HOT_KEY_PRESSED,
                };
                let mut handler_ref: *mut c_void = ptr::null_mut();
                let _ = InstallEventHandler(
                    GetApplicationEventTarget(),
                    carbon_hotkey_handler,
                    1,
                    &spec,
                    ptr::null_mut(),
                    &mut handler_ref,
                );
            }

            let mgr = Self {
                hotkey_ref: Mutex::new(0),
                status: Arc::new(Mutex::new(HotkeyStatus {
                    enabled,
                    shortcut: shortcut.to_string(),
                    active: false,
                    error: None,
                })),
            };
            let _ = mgr.apply(enabled, shortcut);
            mgr
        }

        pub fn apply(&self, enabled: bool, shortcut: &str) -> Result<HotkeyStatus, String> {
            let parsed = if shortcut.trim().is_empty() {
                None
            } else {
                Some(parse_hotkey(shortcut.trim())?)
            };
            let canonical = parsed
                .as_ref()
                .map(|p| p.canonical.clone())
                .unwrap_or_else(|| super::DEFAULT_HOTKEY.to_string());

            let mut guard = self
                .hotkey_ref
                .lock()
                .map_err(|_| "快捷键状态锁异常".to_string())?;
            if *guard != 0 {
                unsafe {
                    let _ = UnregisterEventHotKey(*guard as *mut c_void);
                }
                *guard = 0;
            }

            let st = if !enabled {
                HotkeyStatus {
                    enabled: false,
                    shortcut: canonical,
                    active: false,
                    error: None,
                }
            } else if let Some(p) = parsed {
                match key_to_mac_keycode(&p.key) {
                    Some(kc) => {
                        let id = EventHotKeyID {
                            signature: HOTKEY_SIGNATURE,
                            id: 1,
                        };
                        let mut out_ref: *mut c_void = ptr::null_mut();
                        let rc = unsafe {
                            RegisterEventHotKey(
                                kc,
                                mods_to_mac(&p),
                                id,
                                GetApplicationEventTarget(),
                                0,
                                &mut out_ref,
                            )
                        };
                        if rc == 0 && !out_ref.is_null() {
                            *guard = out_ref as usize;
                            HotkeyStatus {
                                enabled: true,
                                shortcut: canonical,
                                active: true,
                                error: None,
                            }
                        } else {
                            HotkeyStatus {
                                enabled: true,
                                shortcut: canonical.clone(),
                                active: false,
                                error: Some(format!(
                                    "快捷键 {} 注册失败（可能已被占用）",
                                    canonical
                                )),
                            }
                        }
                    }
                    None => HotkeyStatus {
                        enabled: true,
                        shortcut: canonical,
                        active: false,
                        error: Some(format!("不支持的按键: {}", p.key)),
                    },
                }
            } else {
                HotkeyStatus {
                    enabled: false,
                    shortcut: canonical,
                    active: false,
                    error: None,
                }
            };

            if let Ok(mut sg) = self.status.lock() {
                *sg = st.clone();
            }

            if let Some(ref err) = st.error {
                Err(err.clone())
            } else {
                Ok(st)
            }
        }

        pub fn status(&self) -> HotkeyStatus {
            self.status
                .lock()
                .map(|g| g.clone())
                .unwrap_or(HotkeyStatus {
                    enabled: false,
                    shortcut: super::DEFAULT_HOTKEY.to_string(),
                    active: false,
                    error: None,
                })
        }
    }

    pub fn get_foreground_hwnd() -> isize {
        0
    }
    pub fn force_foreground_hwnd(_target_hwnd: isize) {}
    pub fn restore_foreground_hwnd(_prev_hwnd: isize, _self_hwnd: isize) {}
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use std::sync::Mutex;

    use super::parse_hotkey;
    use crate::models::HotkeyStatus;

    pub struct NativeHotkeyManager {
        status: Mutex<HotkeyStatus>,
    }

    impl NativeHotkeyManager {
        pub fn start<F>(enabled: bool, shortcut: &str, _on_trigger: F) -> Self
        where
            F: Fn() + Send + Sync + 'static,
        {
            Self {
                status: Mutex::new(HotkeyStatus {
                    enabled,
                    shortcut: shortcut.to_string(),
                    active: false,
                    error: Some("当前系统暂不支持原生全局快捷键".to_string()),
                }),
            }
        }

        pub fn apply(&self, enabled: bool, shortcut: &str) -> Result<HotkeyStatus, String> {
            let canonical = parse_hotkey(shortcut)
                .map(|p| p.canonical)
                .unwrap_or_else(|_| super::DEFAULT_HOTKEY.to_string());
            let st = HotkeyStatus {
                enabled,
                shortcut: canonical,
                active: false,
                error: Some("当前系统暂不支持原生全局快捷键".to_string()),
            };
            if let Ok(mut g) = self.status.lock() {
                *g = st.clone();
            }
            Ok(st)
        }

        pub fn status(&self) -> HotkeyStatus {
            self.status.lock().unwrap().clone()
        }
    }

    pub fn get_foreground_hwnd() -> isize {
        0
    }
    pub fn force_foreground_hwnd(_target_hwnd: isize) {}
    pub fn restore_foreground_hwnd(_prev_hwnd: isize, _self_hwnd: isize) {}
}

pub use platform::{
    force_foreground_hwnd, get_foreground_hwnd, restore_foreground_hwnd, NativeHotkeyManager,
};

#[derive(Default)]
pub struct QuickAddSession {
    pub active: bool,
    pub was_hidden: bool,
    pub was_shaded: bool,
    pub prev_hwnd: isize,
}

pub struct ManagedHotkey {
    pub inner: Arc<NativeHotkeyManager>,
    pub session: Mutex<QuickAddSession>,
    pub recording: AtomicBool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalizes_valid_hotkeys() {
        let p1 = parse_hotkey("alt+t").unwrap();
        assert_eq!(p1.canonical, "Alt+T");
        assert!(p1.alt && !p1.ctrl && !p1.shift && !p1.super_key);

        let p2 = parse_hotkey("Shift + ctrl + space").unwrap();
        assert_eq!(p2.canonical, "Ctrl+Shift+Space");

        let p3 = parse_hotkey("f8").unwrap();
        assert_eq!(p3.canonical, "F8");

        let p4 = parse_hotkey("cmd+opt+n").unwrap();
        assert_eq!(p4.canonical, "Alt+Super+N");
    }

    #[test]
    fn rejects_invalid_or_unmodified_hotkeys() {
        assert!(parse_hotkey("a").is_err());
        assert!(parse_hotkey("Space").is_err());
        assert!(parse_hotkey("Ctrl+Alt").is_err());
        assert!(parse_hotkey("Alt+A+B").is_err());
    }
}
