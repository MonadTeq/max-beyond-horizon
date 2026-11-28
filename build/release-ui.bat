@echo off
rem Local Windows release build of the game client (vendored SDL3 from source
rem + sound, default features). Run from the repository root.
rem Output: max-brh\target\release\max-brh.exe
setlocal
set CARGO=%USERPROFILE%\.cargo\bin\cargo.exe
if not exist "%CARGO%" set CARGO=cargo
"%CARGO%" build --release --manifest-path "%~dp0..\max-brh\Cargo.toml" -p max_app
if errorlevel 1 exit /b 1
echo EXIT=0
