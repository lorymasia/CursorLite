use super::Error;
use cursorlite::wide;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{Win32::Networking::WinHttp::*, core::w};

struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Result<Self, Error> {
        if raw.is_null() {
            Err(Error::Network)
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

pub(super) fn get(host: &str, path: &str, limit: usize, redirect: bool) -> Result<Vec<u8>, Error> {
    // Synchronous WinHTTP is used only on the settings worker.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("CursorLite"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 5000, 8000, 10000, 15000) == 0 {
            return Err(Error::Network);
        }
        let server = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            server.0,
            w!("GET"),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let policy = if redirect {
            WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
        } else {
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER
        };
        for (key, value) in [
            (WINHTTP_OPTION_REDIRECT_POLICY, policy),
            (WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_COOKIES),
        ] {
            if WinHttpSetOption(req.0, key, (&raw const value).cast(), 4) == 0 {
                return Err(Error::Network);
            }
        }
        let mut status = 0u32;
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
            || WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut 4,
                null_mut(),
            ) == 0
            || status != 200
        {
            return Err(Error::Network);
        }
        let mut data = Vec::with_capacity(if redirect { limit } else { 8192 });
        let mut buf = [0u8; 32768];
        let start = Instant::now();
        loop {
            let mut n = 0;
            if start.elapsed() > Duration::from_secs(90)
                || WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0
            {
                return Err(Error::Network);
            }
            if n == 0 {
                return Ok(data);
            }
            if data.len() + n as usize > limit {
                return Err(Error::Verify);
            }
            data.extend_from_slice(&buf[..n as usize]);
        }
    }
}
