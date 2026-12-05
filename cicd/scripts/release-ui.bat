@echo off
rem Local Windows release build of the game client (vendored SDL3 from source
rem + sound + TLS, default features plus `tls`). Run from the repository root.
rem `tls` makes https:// (api.deepseek.com; historically Horizon over TLS) work
rem without a separate build; ring/rustls are the only extra native components.
rem Output: game-client\target\release\max-brh.exe
setlocal
set CARGO=%USERPROFILE%\.cargo\bin\cargo.exe
if not exist "%CARGO%" set CARGO=cargo
"%CARGO%" build --release --manifest-path "%~dp0..\..\game-client\Cargo.toml" -p max_app --features tls
if errorlevel 1 exit /b 1
echo EXIT=0
