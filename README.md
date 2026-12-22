# PlayCraft

A fast video player for Windows 11, written in Rust.

## Branch names

New branches must use two levels: `<prefix>/<name>`, for example `fix/seek-end` or `feat/playlist`. Flat names such as `fix-seek-end` are rejected by the local pre-push hook.

- Rules: `.githooks/branch-rules.json`
- Enable the check once per clone: `tools\setup_git_hooks.bat`
- Check a name: `py .githooks/branch_check.py --name fix/seek-end`
