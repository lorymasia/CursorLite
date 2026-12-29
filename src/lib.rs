#![allow(unsafe_op_in_unsafe_fn)]
mod model;
pub use model::*;
use std::{fs, mem::size_of, path::PathBuf, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{Registry::*, Threading::*},
        UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
    },
    core::w,
};
pub const OPEN: u32 = WM_APP + 50;
pub const UPDATE: u32 = WM_APP + 51;
pub const PAUSE: u32 = WM_APP + 52;
pub const STATUS: u32 = WM_APP + 53;
pub fn engine() -> HWND {
    unsafe { FindWindowW(w!("#32770"), w!("CursorLite Engine")) }
}
pub fn load() -> Result<Config, String> {
    match fs::read(file()) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e.to_string()),
    }
}
pub fn processes() -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    unsafe {
        EnumWindows(Some(collect), &mut paths as *mut _ as isize);
    }
    paths.sort_by_key(|s| name(s).to_lowercase());
    paths
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap()).join("CursorLite-WinUI/settings.json")
}
pub fn save(cfg: &Config) -> std::io::Result<()> {
    let path = file();
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(cfg)?)?;
    if unsafe {
        MoveFileExW(
            wide(&tmp.to_string_lossy()).as_ptr(),
            wide(&path.to_string_lossy()).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
/// # Safety
/// Pass a window handle obtained from Windows, or a null handle.
pub unsafe fn image(h: HWND) -> Option<String> {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == 0 || pid == GetCurrentProcessId() {
        return None;
    }
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return None;
    }
    let mut buf = [0u16; 2048];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(handle);
    if ok == 0 {
        return None;
    }
    String::from_utf16(&buf[..len as usize]).ok()
}
unsafe extern "system" fn collect(h: HWND, data: isize) -> i32 {
    if IsWindowVisible(h) != 0
        && GetWindowTextLengthW(h) > 0
        && GetWindow(h, GW_OWNER).is_null()
        && let Some(s) = image(h)
    {
        let v = &mut *(data as *mut Vec<String>);
        if !v.contains(&s) {
            v.push(s)
        }
    }
    1
}
/// # Safety
/// The owner must be null or a valid window for the duration of the modal dialog.
pub unsafe fn choose(h: HWND, json: bool, language: Language) -> Option<String> {
    let mut buf = [0u16; 4096];
    let mut of = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        lpstrFilter: if language == Language::En && json {
            w!("Profiles (*.json)\0*.json\0")
        } else if language == Language::En {
            w!("Programs (*.exe)\0*.exe\0")
        } else if json {
            w!("Profili (*.json)\0*.json\0")
        } else {
            w!("Programmi (*.exe)\0*.exe\0")
        },
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if GetOpenFileNameW(&mut of) == 0 {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..buf.iter().position(|&x| x == 0)?]);
    if !s
        .to_ascii_lowercase()
        .ends_with(if json { ".json" } else { ".exe" })
    {
        return None;
    }
    Some(s)
}
pub fn name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
pub fn startup() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("CursorLite"),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    }
}
pub fn set_startup(enable: bool) -> bool {
    unsafe {
        if !enable {
            return !startup() || RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("CursorLite")) == 0;
        }
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let entry = wide(&format!("\"{}\" --tray", exe.display()));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("CursorLite"),
            REG_SZ,
            entry.as_ptr().cast(),
            (entry.len() * 2) as u32,
        ) == 0
    }
}
