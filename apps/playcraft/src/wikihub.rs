//! Works with WikiHub, the program that updates all others: while it looks for updates, this
//! program does not look by itself. And it asks `--version`, see `wikihub.json` in the setup.

/// WikiHub looks for updates; the value is removed together with it.
pub fn updates_us() -> bool {
    number("Software\\WikiHub", "Updates") == Some(1)
}

/// A number below HKEY_CURRENT_USER.
fn number(key: &str, name: &str) -> Option<u32> {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            root: isize,
            key: *const u16,
            name: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut u32,
            size: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x10;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide(name));
    let (mut value, mut size) = (0u32, 4u32);
    // SAFETY: both texts end with 0, and `value` has the four bytes that `size` promises.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut value,
            &mut size,
        )
    };
    (code == 0).then_some(value)
}

/// `--version`: one line for WikiHub, without a window.
pub fn say_version() -> bool {
    use std::io::Write;
    let asked = std::env::args_os().nth(1).is_some_and(|a| a == "--version");
    if asked {
        let _ = writeln!(std::io::stdout(), "{}", env!("CARGO_PKG_VERSION"));
    }
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_value_is_no_number() {
        assert_eq!(number("Software\\No such key of ours", "Updates"), None);
        assert!(!say_version());
    }
}
