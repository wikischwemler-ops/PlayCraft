//! Writes product name, description, version and icon into a finished EXE.
//!
//! The GNU toolchain on the build machine has neither `windres` nor `rc.exe`.
//! Without this information Windows (notification area, Task Manager, autostart)
//! shows only the file name instead of "PlayCraft".
//!
//! Usage: `exe-stamp <exe> <ico> <version>`

use anyhow::{bail, Context, Result};
use editpe::types::{VersionU16, VersionU32};
use editpe::{Image, VersionInfo, VersionStringTable};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [exe, ico, version] = args.as_slice() else {
        bail!("usage: exe-stamp <exe> <ico> <version>");
    };
    let parts: Vec<u16> = version
        .split('.')
        .map(|p| p.parse::<u16>().context("version must consist of numbers"))
        .collect::<Result<_>>()?;
    let n = |i: usize| u32::from(parts.get(i).copied().unwrap_or(0));
    let packed = VersionU32 {
        major: (n(0) << 16) | n(1),
        minor: (n(2) << 16) | n(3),
    };

    let mut image = Image::parse_file(exe).with_context(|| format!("read {exe}"))?;
    let mut res = image.resource_directory().cloned().unwrap_or_default();

    let icon = std::fs::read(ico).with_context(|| format!("read {ico}"))?;
    res.set_main_icon(icon).context("set icon")?;

    let mut info = VersionInfo::default();
    info.info.file_version = packed;
    info.info.product_version = packed;
    info.info.file_os = 0x0004_0004; // VOS_NT_WINDOWS32
    info.info.file_type = 1; // VFT_APP
    let mut table = VersionStringTable {
        key: "040904B0".into(),
        ..Default::default()
    };
    let full = format!("{}.{}.{}.{}", n(0), n(1), n(2), n(3));
    for (k, v) in [
        ("CompanyName", "PlayCraft contributors"),
        ("FileDescription", "PlayCraft"),
        ("FileVersion", full.as_str()),
        ("InternalName", "PlayCraft"),
        ("LegalCopyright", "MIT License"),
        ("OriginalFilename", "PlayCraft.exe"),
        ("ProductName", "PlayCraft"),
        ("ProductVersion", version.as_str()),
    ] {
        table.strings.insert(k.into(), v.into());
    }
    info.strings.push(table);
    info.vars.push(VersionU16 {
        major: 0x0409,
        minor: 1200,
    });
    res.set_version_info(&info)
        .context("set version information")?;

    image
        .set_resource_directory(res)
        .context("write resources")?;
    image
        .write_file(exe)
        .with_context(|| format!("write {exe}"))?;
    println!("{exe}: PlayCraft {version} with icon");
    Ok(())
}
