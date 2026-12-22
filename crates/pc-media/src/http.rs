//! HTTPS GET over WinHTTP, used only by "Check for updates".
//!
//! WinHTTP is part of Windows: no extra network library, system proxy and
//! certificate store are used, redirects (GitHub download links) are followed.

/// Fetches `url` (https only) and returns the body. `accept` sets the Accept header.
#[cfg(windows)]
pub fn get(url: &str, accept: &str) -> anyhow::Result<Vec<u8>> {
    let (status, body, _) = request(url, accept, false)?;
    if status != 200 {
        anyhow::bail!("{} answered with status {status}", host_of(url));
    }
    Ok(body)
}

/// Where `url` redirects to (the `Location` header), without following it.
#[cfg(windows)]
pub fn redirect_target(url: &str) -> anyhow::Result<String> {
    let (status, _, location) = request(url, "text/html", true)?;
    match location {
        Some(l) if (300..400).contains(&status) => Ok(l),
        _ if status == 404 => anyhow::bail!("there is no public release yet"),
        _ => anyhow::bail!("{} answered with status {status}", host_of(url)),
    }
}

fn host_of(url: &str) -> &str {
    let rest = url.strip_prefix("https://").unwrap_or(url);
    rest.split('/').next().unwrap_or(rest)
}

/// One GET; returns status, body and `Location` header.
#[cfg(windows)]
fn request(
    url: &str,
    accept: &str,
    no_redirect: bool,
) -> anyhow::Result<(u32, Vec<u8>, Option<String>)> {
    use anyhow::{bail, Context};
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::*;

    let rest = url
        .strip_prefix("https://")
        .context("only https addresses are allowed")?;
    let (host, path) = rest
        .split_once('/')
        .map_or((rest, "/".to_string()), |(h, p)| (h, format!("/{p}")));

    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: handle came from WinHttpOpen/Connect/OpenRequest.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    // SAFETY: plain WinHTTP calls; every handle is closed by `Handle`.
    unsafe {
        let session = Handle(WinHttpOpen(
            &HSTRING::from(concat!("PlayCraft-Updater/", env!("CARGO_PKG_VERSION"))),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            bail!(
                "network not available: {}",
                windows::core::Error::from_win32()
            );
        }
        // 15 s to resolve/connect, 60 s per send/receive
        let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 60_000, 60_000);
        let connect = Handle(WinHttpConnect(
            session.0,
            &HSTRING::from(host),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if connect.0.is_null() {
            bail!(
                "cannot reach {host}: {}",
                windows::core::Error::from_win32()
            );
        }
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            &HSTRING::from("GET"),
            &HSTRING::from(path.as_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            bail!("request failed: {}", windows::core::Error::from_win32());
        }
        if no_redirect {
            let off: u32 = WINHTTP_DISABLE_REDIRECTS;
            let _ = WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&off.to_ne_bytes()),
            );
        }
        let headers: Vec<u16> = format!("Accept: {accept}\r\n").encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)
            .with_context(|| format!("cannot reach {host}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .with_context(|| format!("no answer from {host}"))?;

        let mut status = 0u32;
        let mut len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut core::ffi::c_void),
            &mut len,
            std::ptr::null_mut(),
        )?;

        let mut location = None;
        if no_redirect {
            let mut buf = vec![0u16; 2048];
            let mut len = (buf.len() * 2) as u32;
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
                &mut len,
                std::ptr::null_mut(),
            )
            .is_ok()
            {
                location = Some(String::from_utf16_lossy(&buf[..len as usize / 2]));
            }
        }
        let mut body = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                buf.len() as u32,
                &mut read,
            )
            .context("download interrupted")?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
        }
        Ok((status, body, location))
    }
}

#[cfg(not(windows))]
pub fn get(_url: &str, _accept: &str) -> anyhow::Result<Vec<u8>> {
    anyhow::bail!("not available on this system")
}

#[cfg(not(windows))]
pub fn redirect_target(_url: &str) -> anyhow::Result<String> {
    anyhow::bail!("not available on this system")
}
