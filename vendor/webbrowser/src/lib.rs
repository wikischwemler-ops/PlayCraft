//! Replacement for `webbrowser::open` (see Cargo.toml).

use std::io::{Error, ErrorKind, Result};

/// Opens an http or https address in the default browser.
pub fn open(url: &str) -> Result<()> {
    let lower = url.trim().to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) || url.contains(char::is_whitespace) {
        return Err(Error::new(ErrorKind::InvalidInput, "only http and https addresses"));
    }
    std::process::Command::new("explorer.exe").arg(url.trim()).spawn().map(|_| ())
}
