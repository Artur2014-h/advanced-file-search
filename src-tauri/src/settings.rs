use anyhow::Result;
use parking_lot::RwLock;
use std::path::PathBuf;

use crate::models::AppSettings;

pub struct SettingsManager {
    path: PathBuf,
    inner: RwLock<AppSettings>,
}

impl SettingsManager {
    pub fn new(path: PathBuf) -> Result<Self> {
        let settings = if path.exists() {
            let data = std::fs::read_to_string(&path).unwrap_or_default();
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            AppSettings::default()
        };
        Ok(Self {
            path,
            inner: RwLock::new(settings),
        })
    }

    pub fn get(&self) -> AppSettings {
        self.inner.read().clone()
    }

    pub fn save(&self, settings: AppSettings) -> Result<AppSettings> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_string_pretty(&settings)?;
        std::fs::write(&self.path, data)?;
        *self.inner.write() = settings.clone();
        apply_autostart(&settings)?;
        Ok(settings)
    }
}

pub fn system_theme() -> String {
    // Windows registry AppsUseLightTheme: 1 = light, 0 = dark.
    #[cfg(target_os = "windows")]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::*;
        unsafe {
            let mut hkey = HKEY::default();
            let sub = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut hkey).is_ok()
            {
                let name = to_wide("AppsUseLightTheme");
                let mut data: u32 = 1;
                let mut len: u32 = std::mem::size_of::<u32>() as u32;
                let mut kind = REG_DWORD;
                let status = RegQueryValueExW(
                    hkey,
                    PCWSTR(name.as_ptr()),
                    None,
                    Some(&mut kind),
                    Some(&mut data as *mut u32 as *mut u8),
                    Some(&mut len),
                );
                let _ = RegCloseKey(hkey);
                if status.is_ok() {
                    return if data == 0 {
                        "dark".to_string()
                    } else {
                        "light".to_string()
                    };
                }
            }
        }
    }
    "light".to_string()
}

pub fn system_language() -> String {
    #[cfg(target_os = "windows")]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::*;
        unsafe {
            let mut hkey = HKEY::default();
            let sub = to_wide("Control Panel\\International");
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut hkey).is_ok()
            {
                let name = to_wide("LocaleName");
                let mut buf = [0u16; 128];
                let mut len: u32 = (buf.len() * 2) as u32;
                let mut kind = REG_SZ;
                let status = RegQueryValueExW(
                    hkey,
                    PCWSTR(name.as_ptr()),
                    None,
                    Some(&mut kind),
                    Some(buf.as_mut_ptr() as *mut u8),
                    Some(&mut len),
                );
                let _ = RegCloseKey(hkey);
                if status.is_ok() {
                    let chars = (len as usize / 2).min(buf.len());
                    let locale = String::from_utf16_lossy(&buf[..chars])
                        .trim_end_matches('\0')
                        .to_lowercase();
                    if locale.starts_with("ru") {
                        return "ru".to_string();
                    }
                    if !locale.is_empty() {
                        return "en".to_string();
                    }
                }
            }
        }
    }
    "en".to_string()
}

pub fn effective_language(settings: &AppSettings) -> String {
    match settings.appearance.language.as_str() {
        "ru" | "en" => settings.appearance.language.clone(),
        _ => system_language(),
    }
}

#[cfg(target_os = "windows")]
fn to_wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn apply_autostart(settings: &AppSettings) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::*;
        unsafe {
            let mut hkey = HKEY::default();
            let sub = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub.as_ptr()),
                0,
                KEY_SET_VALUE | KEY_READ,
                &mut hkey,
            )
            .is_ok()
            {
                let name = to_wide("AdvancedFileSearch");
                if settings.general.run_on_startup {
                    if let Ok(exe) = std::env::current_exe() {
                        let value = format!("\"{}\" --minimized", exe.to_string_lossy());
                        let wide = to_wide(&value);
                        let bytes = std::slice::from_raw_parts(
                            wide.as_ptr() as *const u8,
                            wide.len() * 2,
                        );
                        let _ = RegSetValueExW(hkey, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes));
                    }
                } else {
                    let _ = RegDeleteValueW(hkey, PCWSTR(name.as_ptr()));
                }
                let _ = RegCloseKey(hkey);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = settings;
    }
    Ok(())
}
