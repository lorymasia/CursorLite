use cursorlite::wide;
use std::{mem::size_of, ptr::null_mut};
use windows_reactor::EncodedImage;
use windows_sys::Win32::{
    Graphics::Gdi::*, Storage::FileSystem::GetDriveTypeW, UI::WindowsAndMessaging::*,
};

const SIZE: i32 = 64;
const PIXELS: usize = (SIZE * SIZE * 4) as usize;

// Extract the icon without launching the game. Never resolve UNC paths from imported JSON.
pub fn load(path: &str) -> Option<EncodedImage> {
    let bytes = path.as_bytes();
    if !matches!(bytes,[drive,b':',b'\\'|b'/',..] if drive.is_ascii_alphabetic())
        || path.contains('\0')
        || !path.to_ascii_lowercase().ends_with(".exe")
    {
        return None;
    }
    let root = [bytes[0] as u16, 58, 92, 0];
    // DRIVE_REMOVABLE or DRIVE_FIXED
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3) {
        return None;
    }
    let mut icon = null_mut();
    unsafe {
        if PrivateExtractIconsW(
            wide(path).as_ptr(),
            0,
            SIZE,
            SIZE,
            &mut icon,
            null_mut(),
            1,
            0,
        ) != 1
            || icon.is_null()
        {
            return None;
        }
        let out = draw(icon);
        DestroyIcon(icon);
        out.map(EncodedImage::new)
    }
}

// Draw into a top-down DIB on an opaque tile so legacy mask icons work too.
unsafe fn draw(icon: HICON) -> Option<Vec<u8>> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bmp = vec![0u8; 54 + PIXELS];
    bmp[..2].copy_from_slice(b"BM");
    for (offset, n) in [
        (2, 54 + PIXELS as i32),
        (10, 54),
        (14, 40),
        (18, SIZE),
        (22, -SIZE),
        (26, 1 | (32 << 16)),
        (34, PIXELS as i32),
    ] {
        bmp[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
    }
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut data = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return None;
        }
        let prev = SelectObject(dc, bitmap);
        let ok = if !prev.is_null() && !data.is_null() {
            let pixels = std::slice::from_raw_parts_mut(data.cast::<u8>(), PIXELS);
            for px in pixels.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&[50, 39, 32, 255]);
            }
            let drawn = DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, null_mut(), DI_NORMAL) != 0;
            GdiFlush();
            bmp[54..].copy_from_slice(std::slice::from_raw_parts(data.cast::<u8>(), PIXELS));
            for px in bmp[54..].as_chunks_mut::<4>().0 {
                px[3] = 255
            }
            SelectObject(dc, prev);
            drawn
        } else {
            false
        };
        DeleteDC(dc);
        DeleteObject(bitmap);
        ok.then_some(bmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_sources_use_fallback() {
        for path in [
            "",
            r"\\example.invalid\demo\app.exe",
            "demo.json",
            "game.exe",
        ] {
            assert!(load(path).is_none())
        }
    }
    #[test]
    fn embedded_icon_is_readable() {
        let path = std::env::current_exe().unwrap();
        let image = load(path.to_str().unwrap()).unwrap();
        assert!(
            image.as_bytes()[54..]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| *p != [50, 39, 32, 255])
        );
    }
}
