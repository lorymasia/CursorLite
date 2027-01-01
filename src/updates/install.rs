use super::{Download, Error, VERSION};
use cursorlite::{PAUSE, STATUS, engine, image};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::ffi::OsStrExt,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::Duration,
};
use windows_sys::Win32::{Storage::FileSystem::MoveFileW, UI::WindowsAndMessaging::*};

// Never overwrite an existing backup or an unexpected file at the destination.
fn move_new(from: &Path, to: &Path) -> Result<(), Error> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        Err(Error::Install)
    } else {
        Ok(())
    }
}
// Keep a read-only handle through process creation. Avoid a second full-size buffer.
fn verified_file(exe: &Path, data: &Download) -> Result<File, Error> {
    let mut f = File::options()
        .read(true)
        .share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ)
        .open(exe)
        .map_err(|_| Error::Install)?;
    if f.metadata().map_err(|_| Error::Install)?.len() != data.0.len() as u64 {
        return Err(Error::Verify);
    }
    let mut buf = [0; 32768];
    for chunk in data.0.chunks(buf.len()) {
        f.read_exact(&mut buf[..chunk.len()])
            .map_err(|_| Error::Verify)?;
        if &buf[..chunk.len()] != chunk {
            return Err(Error::Verify);
        }
    }
    Ok(f)
}
fn swap(exe: &Path, data: &Download, restart: impl FnOnce() -> bool) -> Result<(), Error> {
    let tmp = exe.with_extension(format!("{}.part", std::process::id()));
    let backup = exe.with_extension(format!("exe.{VERSION}.bak"));
    let mut f = File::create_new(&tmp).map_err(|_| Error::Install)?;
    let result = f.write_all(&data.0).and_then(|_| f.sync_all());
    drop(f);
    let result = (|| {
        result.map_err(|_| Error::Install)?;
        move_new(exe, &backup)?;
        if move_new(&tmp, exe).is_err() {
            move_new(&backup, exe).map_err(|_| Error::Recovery)?;
            return Err(Error::Install);
        }
        let launch = verified_file(exe, data).and_then(|_lock| {
            if restart() {
                Ok(())
            } else {
                Err(Error::Install)
            }
        });
        if let Err(error) = launch {
            move_new(exe, &tmp).map_err(|_| Error::Recovery)?;
            move_new(&backup, exe).map_err(|_| Error::Recovery)?;
            return Err(error);
        }
        Ok(())
    })();
    let _ = fs::remove_file(tmp);
    result
}

fn start(exe: &Path, paused: bool) -> bool {
    let Ok(mut child) = Command::new(exe).arg("--tray").spawn() else {
        return false;
    };
    for _ in 0..60 {
        sleep(Duration::from_millis(50));
        if child.try_wait().ok().flatten().is_some() {
            return false;
        }
        let h = engine();
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
            if pid == child.id() && super::super::settings::call(STATUS) != 0 {
                if paused {
                    super::super::settings::call(PAUSE);
                }
                return true;
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

pub fn install(data: &Download) -> Result<(), Error> {
    let exe = std::env::current_exe().map_err(|_| Error::Install)?;
    let h = engine();
    let state = super::super::settings::call(STATUS);
    if state == 0 || unsafe { image(h) }.map(PathBuf::from).as_ref() != Some(&exe) {
        return Err(Error::Busy);
    }
    let mut stopped = false;
    let result = swap(&exe, data, || {
        if unsafe { PostMessageW(h, WM_CLOSE, 0, 0) } == 0 {
            return false;
        }
        for _ in 0..60 {
            sleep(Duration::from_millis(50));
            if engine().is_null() {
                stopped = true;
                return start(&exe, state == 2);
            }
        }
        false
    });
    if result == Err(Error::Install) && stopped && !start(&exe, state == 2) {
        return Err(Error::Recovery);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_and_rollback() {
        let dir = std::env::temp_dir().join(format!("cursorlite-swap-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let exe = dir.join("CursorLite.exe");
        let backup = exe.with_extension(format!("exe.{VERSION}.bak"));
        fs::write(&exe, b"old").unwrap();
        let data = Download(b"new".to_vec());
        assert_eq!(swap(&exe, &data, || false), Err(Error::Install));
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        swap(&exe, &data, || true).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(fs::read(&backup).unwrap(), b"old");
        assert_eq!(swap(&exe, &data, || true), Err(Error::Install));
        assert_eq!(fs::read(&backup).unwrap(), b"old");
        fs::remove_file(backup).unwrap();
        fs::remove_file(exe).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
