//! 跨平台登录开机自启动（零额外依赖）
//! - Windows: 读写当前用户注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `TODOT` 键值
//! - macOS:   读写 `~/Library/LaunchAgents/com.todot.desktop.plist`
//! - 始终以操作系统真实状态为准，确保与任务管理器/系统登录项完全一致。

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr;

    const HKEY_CURRENT_USER: isize = -2147483647i32 as isize;
    const KEY_READ: u32 = 0x20019;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegCreateKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *const std::ffi::c_void,
            phk_result: *mut isize,
            lpdw_disposition: *mut u32,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(hkey: isize, lp_value_name: *const u16) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn read_value_for(value_name: &str) -> Option<String> {
        let subkey = wide_null(RUN_SUBKEY);
        let name = wide_null(value_name);
        unsafe {
            let mut hkey: isize = 0;
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return None;
            }
            let mut val_type: u32 = 0;
            let mut buf_bytes: u32 = 0;
            let rc = RegQueryValueExW(
                hkey,
                name.as_ptr(),
                ptr::null_mut(),
                &mut val_type,
                ptr::null_mut(),
                &mut buf_bytes,
            );
            if rc != ERROR_SUCCESS || buf_bytes == 0 {
                let _ = RegCloseKey(hkey);
                return None;
            }
            let mut raw = vec![0u8; buf_bytes as usize];
            let rc2 = RegQueryValueExW(
                hkey,
                name.as_ptr(),
                ptr::null_mut(),
                &mut val_type,
                raw.as_mut_ptr(),
                &mut buf_bytes,
            );
            let _ = RegCloseKey(hkey);
            if rc2 != ERROR_SUCCESS {
                return None;
            }
            let u16s: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&w| w != 0)
                .collect();
            let s = String::from_utf16_lossy(&u16s).trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        }
    }

    pub fn is_enabled_for(value_name: &str) -> bool {
        read_value_for(value_name).is_some()
    }

    pub fn set_enabled_for(value_name: &str, enabled: bool) -> Result<bool, String> {
        let subkey = wide_null(RUN_SUBKEY);
        let name = wide_null(value_name);

        unsafe {
            let mut hkey: isize = 0;
            let mut disp: u32 = 0;
            let rc = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                ptr::null(),
                0,
                KEY_SET_VALUE | KEY_READ,
                ptr::null(),
                &mut hkey,
                &mut disp,
            );
            if rc != ERROR_SUCCESS {
                return Err(format!("无法打开开机自启注册表项 (错误码 {})", rc));
            }

            let result = if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("无法获取程序路径: {}", e))?;
                let cmd = format!("\"{}\"", exe.display());
                let wide = wide_null(&cmd);
                let byte_len = (wide.len() * 2) as u32;
                let wr = RegSetValueExW(
                    hkey,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    byte_len,
                );
                if wr == ERROR_SUCCESS {
                    Ok(true)
                } else {
                    Err(format!("写入开机自启失败 (错误码 {})", wr))
                }
            } else {
                let dr = RegDeleteValueW(hkey, name.as_ptr());
                if dr == ERROR_SUCCESS || dr == ERROR_FILE_NOT_FOUND {
                    Ok(false)
                } else {
                    Err(format!("取消开机自启失败 (错误码 {})", dr))
                }
            };

            let _ = RegCloseKey(hkey);
            result
        }
    }

    pub fn sync_path_if_enabled_for(value_name: &str) {
        if let Some(existing) = read_value_for(value_name) {
            if let Ok(exe) = std::env::current_exe() {
                let exe_str = exe.display().to_string();
                // 避免在 cargo test 临时二进制下改写生产自启路径
                if exe_str.contains("\\deps\\") {
                    return;
                }
                let expected = format!("\"{}\"", exe_str);
                if !existing.eq_ignore_ascii_case(&expected) {
                    let _ = set_enabled_for(value_name, true);
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::fs;
    use std::path::PathBuf;

    fn plist_path(label: &str) -> Option<PathBuf> {
        let home = dirs::home_dir()?;
        Some(
            home.join("Library")
                .join("LaunchAgents")
                .join(format!("{}.plist", label)),
        )
    }

    fn xml_escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }

    pub fn is_enabled_for(label: &str) -> bool {
        plist_path(label).map(|p| p.is_file()).unwrap_or(false)
    }

    pub fn set_enabled_for(label: &str, enabled: bool) -> Result<bool, String> {
        let path = plist_path(label).ok_or_else(|| "无法定位 LaunchAgents 目录".to_string())?;
        if enabled {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("无法创建 LaunchAgents 目录: {}", e))?;
            }
            let exe = std::env::current_exe()
                .map_err(|e| format!("无法获取程序路径: {}", e))?;
            let plist = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#,
                xml_escape(label),
                xml_escape(&exe.display().to_string())
            );
            fs::write(&path, plist).map_err(|e| format!("写入开机自启配置失败: {}", e))?;
            Ok(true)
        } else {
            if path.exists() {
                fs::remove_file(&path).map_err(|e| format!("移除开机自启配置失败: {}", e))?;
            }
            Ok(false)
        }
    }

    pub fn sync_path_if_enabled_for(label: &str) {
        if is_enabled_for(label) {
            if let Ok(exe) = std::env::current_exe() {
                if !exe.display().to_string().contains("/deps/") {
                    let _ = set_enabled_for(label, true);
                }
            }
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    pub fn is_enabled_for(_key: &str) -> bool {
        false
    }
    pub fn set_enabled_for(_key: &str, _enabled: bool) -> Result<bool, String> {
        Err("当前系统暂不支持一键配置开机自启".to_string())
    }
    pub fn sync_path_if_enabled_for(_key: &str) {}
}

#[cfg(target_os = "windows")]
const PROD_KEY: &str = "TODOT";

#[cfg(not(target_os = "windows"))]
const PROD_KEY: &str = "com.todot.desktop";

pub fn is_enabled() -> bool {
    platform::is_enabled_for(PROD_KEY)
}

pub fn set_enabled(enabled: bool) -> Result<bool, String> {
    platform::set_enabled_for(PROD_KEY, enabled)
}

pub fn sync_path_if_enabled() {
    platform::sync_path_if_enabled_for(PROD_KEY);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_toggle_roundtrip_and_cleanup() {
        let test_key = format!("TODOT_UnitTest_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        assert!(!platform::is_enabled_for(&test_key));

        let enabled = platform::set_enabled_for(&test_key, true).expect("enable should succeed");
        assert!(enabled);
        assert!(platform::is_enabled_for(&test_key));

        let disabled = platform::set_enabled_for(&test_key, false).expect("disable should succeed");
        assert!(!disabled);
        assert!(!platform::is_enabled_for(&test_key));
    }
}
