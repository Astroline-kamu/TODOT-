//! 跨平台单实例保护（防双开）与已有窗口唤起
//! - Windows: 使用 Win32 命名互斥体 `CreateMutexW` + 命名事件 `CreateEventW`，
//!            二次启动时触发事件唤醒首个实例（托盘隐藏/边缘收起均可恢复）并立即安全退出，
//!            绝不触碰本地 SQLite 或争抢全局快捷键。
//! - macOS / Linux: 使用 Unix Domain Socket 绑定单实例并通知已有进程激活主窗口。

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const EVENT_MODIFY_STATE: u32 = 0x0002;
    const WAIT_OBJECT_0: u32 = 0;
    const INFINITE: u32 = 0xFFFF_FFFF;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *const c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> isize;
        fn CreateEventW(
            lp_event_attributes: *const c_void,
            b_manual_reset: i32,
            b_initial_state: i32,
            lp_name: *const u16,
        ) -> isize;
        fn OpenEventW(dw_desired_access: u32, b_inherit_handle: i32, lp_name: *const u16) -> isize;
        fn SetEvent(h_event: isize) -> i32;
        fn WaitForSingleObject(h_handle: isize, dw_milliseconds: u32) -> u32;
        fn CloseHandle(h_object: isize) -> i32;
        fn GetLastError() -> u32;
    }

    fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct SingleInstanceGuard {
        mutex_handle: isize,
        event_handle: isize,
        shutdown: Arc<AtomicBool>,
    }

    impl SingleInstanceGuard {
        pub fn acquire_with_names(mutex_name: &str, event_name: &str) -> Option<Self> {
            let m_wide = wide_null(mutex_name);
            let e_wide = wide_null(event_name);

            unsafe {
                let h_mutex = CreateMutexW(std::ptr::null(), 1, m_wide.as_ptr());
                if h_mutex == 0 {
                    // 极端情况下无法创建系统互斥体，不阻断启动
                    return Some(Self {
                        mutex_handle: 0,
                        event_handle: 0,
                        shutdown: Arc::new(AtomicBool::new(false)),
                    });
                }

                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(h_mutex);
                    // 通知已运行的 TODOT 主实例激活并显示主窗口
                    let h_evt = OpenEventW(EVENT_MODIFY_STATE, 0, e_wide.as_ptr());
                    if h_evt != 0 {
                        let _ = SetEvent(h_evt);
                        let _ = CloseHandle(h_evt);
                    }
                    return None;
                }

                // 自动重置事件，供后续二次启动进程唤醒当前实例
                let h_event = CreateEventW(std::ptr::null(), 0, 0, e_wide.as_ptr());
                Some(Self {
                    mutex_handle: h_mutex,
                    event_handle: h_event,
                    shutdown: Arc::new(AtomicBool::new(false)),
                })
            }
        }

        pub fn listen_activations<F>(&self, on_activate: F)
        where
            F: Fn() + Send + Sync + 'static,
        {
            if self.event_handle == 0 {
                return;
            }
            let h_evt = self.event_handle;
            let stop = Arc::clone(&self.shutdown);
            thread::spawn(move || loop {
                let wait_res = unsafe { WaitForSingleObject(h_evt, INFINITE) };
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                if wait_res == WAIT_OBJECT_0 {
                    on_activate();
                } else {
                    break;
                }
            });
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::SeqCst);
            unsafe {
                if self.event_handle != 0 {
                    let _ = SetEvent(self.event_handle);
                    let _ = CloseHandle(self.event_handle);
                    self.event_handle = 0;
                }
                if self.mutex_handle != 0 {
                    let _ = CloseHandle(self.mutex_handle);
                    self.mutex_handle = 0;
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use std::fs;
    use std::io::Write;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;

    pub struct SingleInstanceGuard {
        sock_path: PathBuf,
        listener: Option<UnixListener>,
        shutdown: Arc<AtomicBool>,
    }

    impl SingleInstanceGuard {
        pub fn acquire_with_names(mutex_name: &str, _event_name: &str) -> Option<Self> {
            let safe: String = mutex_name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let sock_path = std::env::temp_dir().join(format!("{}.sock", safe));

            if let Ok(mut stream) = UnixStream::connect(&sock_path) {
                let _ = stream.write_all(b"ACTIVATE\n");
                return None;
            }

            let _ = fs::remove_file(&sock_path);
            let listener = UnixListener::bind(&sock_path).ok();
            Some(Self {
                sock_path,
                listener,
                shutdown: Arc::new(AtomicBool::new(false)),
            })
        }

        pub fn listen_activations<F>(&self, on_activate: F)
        where
            F: Fn() + Send + Sync + 'static,
        {
            let Some(ref l) = self.listener else {
                return;
            };
            let Ok(cloned) = l.try_clone() else {
                return;
            };
            let stop = Arc::clone(&self.shutdown);
            thread::spawn(move || {
                for conn in cloned.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    if conn.is_ok() {
                        on_activate();
                    }
                }
            });
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::SeqCst);
            let _ = UnixStream::connect(&self.sock_path);
            let _ = fs::remove_file(&self.sock_path);
        }
    }
}

pub use platform::SingleInstanceGuard;

const PROD_MUTEX_NAME: &str = "Local\\TODOT_Desktop_SingleInstance_Mutex";
const PROD_EVENT_NAME: &str = "Local\\TODOT_Desktop_Activate_Event";

pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    SingleInstanceGuard::acquire_with_names(PROD_MUTEX_NAME, PROD_EVENT_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn blocks_second_instance_and_signals_first_to_activate() {
        // macOS 的 socket 路径最长 104 字节，临时目录已占掉一半，随机码只取一截
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let m = format!("Local\\TODOT_Test_Mutex_{}", suffix);
        let e = format!("Local\\TODOT_Test_Event_{}", suffix);

        let first = SingleInstanceGuard::acquire_with_names(&m, &e)
            .expect("first instance should acquire lock");

        let activated = Arc::new(AtomicBool::new(false));
        let act_clone = Arc::clone(&activated);
        first.listen_activations(move || {
            act_clone.store(true, Ordering::SeqCst);
        });

        // 模拟二次双击启动：必须被拦截且唤醒首个实例
        let second = SingleInstanceGuard::acquire_with_names(&m, &e);
        assert!(second.is_none(), "second instance must be rejected");

        for _ in 0..30 {
            if activated.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            activated.load(Ordering::SeqCst),
            "first instance activation callback should have been signaled"
        );

        // 释放首个实例后，新实例应可重新获取锁
        drop(first);
        std::thread::sleep(Duration::from_millis(30));
        let third = SingleInstanceGuard::acquire_with_names(&m, &e);
        assert!(third.is_some(), "third instance should succeed after first drops");
    }
}
