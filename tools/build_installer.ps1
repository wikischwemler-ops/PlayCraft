# Builds PlayCraft in release mode and creates the installer with Inno Setup 6.
# Run from the repository root: powershell -ExecutionPolicy Bypass -File tools\build_installer.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
# A separate gcc on the PATH (llvm-mingw) would replace Rust's own linker and break the build
$env:PATH = ($env:PATH -split ';' | Where-Object { $_ -and $_ -notmatch 'llvm-mingw' }) -join ';'
# No local folders or user names in the released program (panic messages carry source paths)
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$cargoHome=cargo$([char]0x1f)--remap-path-prefix=$root=playcraft"
cargo build --release -p playcraft -p playcraft-mcp -p exe-stamp
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

New-Item -ItemType Directory -Force target\installer | Out-Null
# GUI program: wait for it to exit
Start-Process -Wait -FilePath target\release\PlayCraft.exe -ArgumentList '--write-icon', "$root\target\installer\playcraft.ico"
if (-not (Test-Path target\installer\playcraft.ico)) { throw 'Icon was not created' }
# Write product name, version and icon into the EXE (otherwise Windows shows only the file name)
& target\release\exe-stamp.exe target\release\PlayCraft.exe target\installer\playcraft.ico $version
if ($LASTEXITCODE -ne 0) { throw 'exe-stamp failed' }

foreach ($exe in 'PlayCraft.exe', 'playcraft-mcp.exe') {
    $raw = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$root\target\release\$exe"))
    foreach ($private in $env:USERPROFILE, $root) {
        if ($raw.IndexOf($private, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$exe contains the local path $private" }
    }
}

# The installer ships the licence texts of all linked components
python tools\make_third_party_licenses.py --check
if ($LASTEXITCODE -ne 0) { throw 'THIRD-PARTY-LICENSES.txt is out of date' }

# Animation frames for the "How PlayCraft works" page (needs Python 3 with Pillow)
python tools\make_howto_frames.py
if ($LASTEXITCODE -ne 0) { throw 'make_howto_frames.py failed (Python 3 with Pillow required)' }

$iscc = @($env:ISCC, "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
    Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 (ISCC.exe) not found; specify the path in $env:ISCC' }
& $iscc "/DAppVersion=$version" packaging\playcraft.iss
if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }
# Files of a release: setup, MCP server and the checksums the updater compares with
Copy-Item target\release\playcraft-mcp.exe target\installer
$files = "PlayCraft-Setup-$version.exe", 'playcraft-mcp.exe'
$sums = $files | ForEach-Object { "$((Get-FileHash "target\installer\$_" -Algorithm SHA256).Hash.ToLower())  $_`n" }
[IO.File]::WriteAllText("$root\target\installer\SHA256SUMS.txt", -join $sums)
Get-ChildItem target\installer\*.exe | ForEach-Object { "$($_.Name)  $([math]::Round($_.Length/1MB,1)) MB" }
