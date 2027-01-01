#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
use cursorlite::*;
use std::{
    cell::{Cell, RefCell},
    fs,
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{
            Accessibility::*,
            Input::KeyboardAndMouse::*,
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
const TRAY: u32 = WM_APP + 10;
const REFRESH: u32 = WM_APP + 11;
thread_local! {
 static INFO:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};
 static WINDOW:Cell<HWND>=const{Cell::new(null_mut())};
 static STATE:RefCell<App>=RefCell::new(App::default());
}
unsafe fn message(h: HWND, s: &str) {
    if h.is_null() {
        MessageBoxW(
            h,
            wide(s).as_ptr(),
            w!("CursorLite Engine"),
            MB_ICONINFORMATION,
        );
    } else {
        INFO.with(|v| v.borrow_mut().push(s.into()));
        PostMessageW(h, WM_APP + 12, 0, 0);
    }
}
unsafe fn bounds(h: HWND, monitor: bool) -> Option<[i32; 4]> {
    let r = if monitor {
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) == 0 {
            return None;
        }
        m.rcMonitor
    } else {
        let mut r = RECT::default();
        let mut pos = POINT::default();
        if GetClientRect(h, &mut r) == 0 || ClientToScreen(h, &mut pos) == 0 {
            return None;
        }
        return Some([pos.x, pos.y, pos.x + r.right, pos.y + r.bottom]);
    };
    Some([r.left, r.top, r.right, r.bottom])
}
fn arr(r: RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}
struct Guard {
    window: HWND,
    pid: u32,
    profile: usize,
    owned: Option<[i32; 4]>,
}

fn needs_clip(current: [i32; 4], target: [i32; 4], owned: Option<[i32; 4]>) -> bool {
    // Follow a moved window even when our previous clip fits inside it.
    if owned == Some(current) {
        return current != target;
    }
    current[0] < target[0]
        || current[1] < target[1]
        || current[2] > target[2]
        || current[3] > target[3]
}

fn check_ms(interval: u32) -> u32 {
    if interval == 0 { 16 } else { interval }
}

#[derive(Default)]
struct App {
    cfg: Config,

    paused: bool,
    observed: HWND,
    locked: Option<Guard>,
    tray: bool,
    restart: u32,
    registered: bool,
}
impl App {
    fn log(&self, level: usize, event: &str) {
        use std::io::Write;
        if self.cfg.log == 0 || level > self.cfg.log {
            return;
        }
        let path = file().with_extension("log");
        if path.metadata().is_ok_and(|m| m.len() > 524288) {
            let _ = fs::rename(&path, path.with_extension("previous.log"));
        }
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{:?} {}", std::time::SystemTime::now(), event);
        }
    }
    unsafe fn release(&mut self, h: HWND) {
        KillTimer(h, 1);

        if let Some(last) = self.locked.take().and_then(|guard| guard.owned) {
            let mut r = RECT::default();
            if GetClipCursor(&mut r) != 0 && arr(r) == last {
                ClipCursor(null());
            }
            self.log(2, self.cfg.language.text("Rilascio", "Released"));
        }
    }
    unsafe fn sync(&mut self, h: HWND) {
        if self.paused {
            self.release(h);
            return;
        }
        let fg = GetForegroundWindow();
        self.observed = fg;
        if fg.is_null() || IsIconic(fg) != 0 {
            self.release(h);
            return;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(fg, &mut pid);
        if self
            .locked
            .as_ref()
            .is_some_and(|g| g.window != fg || g.pid != pid)
        {
            self.release(h);
        }
        if pid == 0 {
            return;
        }
        // Reload drops the guard before replacing the profile list.
        if self.locked.is_none() {
            let Some(path) = image(fg) else {
                return;
            };
            let Some(index) = self.cfg.profiles.iter().position(|p| p.matches(&path)) else {
                return;
            };
            let interval = check_ms(self.cfg.profiles[index].interval);
            if SetTimer(h, 1, interval, None) == 0 {
                self.log(1, self.cfg.language.text("Errore timer", "Timer error"));
                return;
            }
            self.locked = Some(Guard {
                window: fg,
                pid,
                profile: index,
                owned: None,
            });
        }
        let guard = self.locked.as_mut().unwrap();
        let profile = &self.cfg.profiles[guard.profile];
        let Some([l, t, r, b]) = bounds(fg, profile.monitor).and_then(|rect| profile.inset(rect))
        else {
            self.release(h);
            self.log(
                1,
                self.cfg
                    .language
                    .text("Margini non validi", "Invalid margins"),
            );
            return;
        };
        let mut actual = RECT::default();
        if GetClipCursor(&mut actual) == 0 {
            return;
        }
        let current = arr(actual);
        if guard.owned != Some(current) {
            guard.owned = None;
        }
        if !needs_clip(current, [l, t, r, b], guard.owned) {
            return;
        }
        let clip = RECT {
            left: l,
            top: t,
            right: r,
            bottom: b,
        };
        if GetForegroundWindow() != fg {
            self.release(h);
            return;
        }
        if ClipCursor(&clip) == 0 {
            self.release(h);
            self.log(
                1,
                self.cfg
                    .language
                    .text("Errore ClipCursor", "ClipCursor error"),
            );
            self.log(
                1,
                self.cfg
                    .language
                    .text("Blocco non riuscito", "Could not lock cursor"),
            );
            return;
        }
        guard.owned = Some(arr(clip));
        self.log(2, self.cfg.language.text("Blocco", "Locked"));
    }
    unsafe fn icon(&mut self, h: HWND, op: u32) {
        let mut n = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: h,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            hIcon: LoadIconW(GetModuleHandleW(null()), 1usize as _),
            ..Default::default()
        };
        let tip = wide("CursorLite");
        n.szTip[..tip.len()].copy_from_slice(&tip);
        self.tray = Shell_NotifyIconW(op, &n) != 0 && op == NIM_ADD;
    }
}
unsafe fn register(h: HWND, key: u16) -> bool {
    if key == 0 {
        return true;
    }
    let flags = (key >> 8) as u32;
    let mods = ((flags & 1) << 2) | (flags & 2) | ((flags & 4) >> 2);
    RegisterHotKey(
        h,
        77,
        mods | MOD_NOREPEAT | if key & 0x8000 != 0 { MOD_WIN } else { 0 },
        (key & 255) as u32,
    ) != 0
}
unsafe fn show(h: HWND) {
    let ui = FindWindowW(null(), w!("CursorLite"));
    if !ui.is_null() {
        ShowWindow(ui, SW_RESTORE);
        SetForegroundWindow(ui);
        return;
    }
    if std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg("--settings").spawn())
        .is_err()
    {
        message(
            h,
            load().unwrap_or_default().language.text(
                "Impossibile aprire le impostazioni.",
                "Could not open settings.",
            ),
        );
    }
}
impl App {
    unsafe fn reload(&mut self, h: HWND) -> bool {
        let Ok(next) = load() else {
            message(
                h,
                self.cfg
                    .language
                    .text("Impostazioni non leggibili.", "Could not read settings."),
            );
            return false;
        };
        if self.cfg.key != next.key || !self.registered {
            UnregisterHotKey(h, 77);
            if !register(h, next.key) {
                self.registered = register(h, self.cfg.key);
                return false;
            }
            self.registered = true;
        }
        self.release(h);
        self.cfg = next;
        self.sync(h);
        true
    }
    unsafe fn handle(&mut self, h: HWND, msg: u32, a: usize, b: isize) -> isize {
        match msg {
            WM_INITDIALOG => {
                self.restart = RegisterWindowMessageW(w!("TaskbarCreated"));
                self.icon(h, NIM_ADD);
                if !self.reload(h) {
                    self.cfg = load().unwrap_or_default();
                    message(
                        h,
                        self.cfg.language.text(
                            "Controlla il profilo o la scorciatoia globale.",
                            "Check the profile or global shortcut.",
                        ),
                    );
                }
            }
            OPEN => show(h),
            UPDATE | STATUS => {
                let ok = msg == STATUS || self.reload(h);
                SetWindowLongPtrW(
                    h,
                    DWLP_MSGRESULT as i32,
                    if !ok {
                        0
                    } else if self.paused {
                        2
                    } else {
                        1
                    },
                );
                return 1;
            }
            PAUSE | WM_HOTKEY | WM_COMMAND if msg == PAUSE || a == 77 || a == 31 => {
                self.paused = !self.paused;
                self.sync(h);
            }
            WM_COMMAND if a == 34 => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }

            REFRESH => self.sync(h),
            WM_TIMER if a == 1 && self.locked.is_some() => self.sync(h),
            WM_TIMER if a == 2 => {
                let fg = GetForegroundWindow();
                if !self.paused
                    && (self.observed != fg || self.locked.is_some() && IsIconic(fg) != 0)
                {
                    self.sync(h)
                }
            }
            TRAY if b as u32 == WM_LBUTTONUP => show(h),
            WM_CLOSE => {
                self.release(h);
                UnregisterHotKey(h, 77);
                self.icon(h, NIM_DELETE);
                PostQuitMessage(0);
            }
            WM_ENDSESSION if a != 0 => self.release(h),
            _ if msg != 0 && msg == self.restart => {
                self.icon(h, NIM_ADD);
                if !self.tray {
                    show(h)
                }
            }
            _ => return 0,
        }
        1
    }
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, a: usize, b: isize) -> isize {
    // Modal dialogs pump messages. Release the state borrow before opening them.
    if msg == WM_APP + 12 {
        let item = INFO.with(|v| v.borrow_mut().pop());
        if let Some(s) = item {
            MessageBoxW(
                h,
                wide(&s).as_ptr(),
                w!("CursorLite Engine"),
                MB_ICONINFORMATION,
            );
        }
        return 1;
    }
    if msg == TRAY && b as u32 == WM_RBUTTONUP {
        let menu = CreatePopupMenu();
        let lang = STATE.with(|s| s.borrow().cfg.language);
        AppendMenuW(
            menu,
            0,
            1,
            if lang == Language::En {
                w!("Open CursorLite")
            } else {
                w!("Apri CursorLite")
            },
        );
        AppendMenuW(
            menu,
            0,
            31,
            if STATE.with(|s| s.borrow().paused) {
                if lang == Language::En {
                    w!("Resume")
                } else {
                    w!("Riprendi")
                }
            } else {
                if lang == Language::En {
                    w!("Pause")
                } else {
                    w!("Pausa")
                }
            },
        );
        AppendMenuW(
            menu,
            0,
            34,
            if lang == Language::En {
                w!("Exit")
            } else {
                w!("Esci")
            },
        );
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(h);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            h,
            null(),
        );
        DestroyMenu(menu);
        if id == 1 {
            show(h)
        } else {
            if id != 0 {
                PostMessageW(h, WM_COMMAND, id as usize, 0);
            }
        }
        return 1;
    }
    STATE.with(|cell| match cell.try_borrow_mut() {
        Ok(mut s) => s.handle(h, msg, a, b),
        Err(_) => 0,
    })
}
unsafe extern "system" fn foreground(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    WINDOW.with(|w| {
        if !w.get().is_null() {
            PostMessageW(w.get(), REFRESH, 0, 0);
        }
    });
}
mod game_icon;
mod settings;
mod updates;
fn main() {
    let mode = std::env::args_os().nth(1);
    if mode.as_deref() == Some(std::ffi::OsStr::new("--settings")) {
        settings::run();
        return;
    }
    let tray = mode.as_deref() == Some(std::ffi::OsStr::new("--tray"));
    unsafe {
        let mutex = CreateMutexW(null(), 0, w!("Local\\CursorLite.v2.Engine"));
        if mutex.is_null() {
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(w!("#32770"), w!("CursorLite Engine"));
            if !tray && !h.is_null() {
                PostMessageW(h, OPEN, 0, 0);
            }
            return;
        }

        let h = CreateDialogParamW(
            GetModuleHandleW(null()),
            100usize as _,
            null_mut(),
            Some(dialog),
            0,
        );
        if h.is_null() {
            message(
                null_mut(),
                &format!(
                    "{} ({})",
                    load()
                        .unwrap_or_default()
                        .language
                        .text("Avvio non riuscito", "Startup failed"),
                    GetLastError()
                ),
            );
            return;
        }
        WINDOW.with(|w| w.set(h));
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if SetTimer(h, 2, 200, None) == 0 {
            message(
                h,
                load().unwrap_or_default().language.text(
                    "Monitoraggio della finestra non disponibile.",
                    "Window monitoring unavailable.",
                ),
            );
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
        if !tray || !STATE.with(|s| s.borrow().tray) {
            show(h)
        }
        PostMessageW(h, REFRESH, 0, 0);
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(h, &m) == 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
        STATE.with(|s| s.borrow_mut().release(h));
        DestroyWindow(h);
        CloseHandle(mutex);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TARGET: [i32; 4] = [-1920, 0, 0, 1080];

    #[test]
    fn only_repair_lost_limits() {
        assert!(!needs_clip(TARGET, TARGET, None));
        assert!(!needs_clip(TARGET, TARGET, Some(TARGET)));
        assert!(!needs_clip([-961, 540, -960, 541], TARGET, Some(TARGET)));
        for expanded in [
            [-1920, 0, 1920, 1080],
            [-1921, 0, 0, 1080],
            [-1920, -1, 0, 1080],
            [-1920, 0, 0, 1081],
        ] {
            assert!(needs_clip(expanded, TARGET, Some(TARGET)));
        }
    }

    #[test]
    fn follow_resize_only_for_our_own_clip() {
        let smaller = [-1500, 0, 0, 900];
        assert!(needs_clip(smaller, TARGET, Some(smaller)));
        assert!(!needs_clip(smaller, TARGET, None));
    }

    #[test]
    fn automatic_and_custom_intervals() {
        assert_eq!(check_ms(0), 16);
        assert_eq!(check_ms(500), 500);
    }
}
