@echo off
rem Enables the Git hooks from .githooks (new branches must be two-level xxx/yyy). Run once per clone.
cd /d "%~dp0.."
git config core.hooksPath .githooks || (echo Git not found. & pause & exit /b 1)
echo Git hooks active: new branches must be two-level, e.g. fix/tray-icon or %USERNAME%/overlay-frame.
echo Rules: .githooks\branch-rules.json
pause
