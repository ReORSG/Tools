@echo off
setlocal
cd /d "%~dp0"
if errorlevel 1 exit /b 1

set "BUNDLED=%~dp0native\win32-%PROCESSOR_ARCHITECTURE%\tools-desktop.exe"
if exist "%BUNDLED%" goto :bundled

cargo run --release --offline --locked --manifest-path desktop/Cargo.toml -- %*
if errorlevel 1 (
    echo Native Tools could not start. Verify the Rust toolchain and cached dependencies.
    exit /b 1
)
exit /b 0

:bundled
"%BUNDLED%" %*
exit /b %ERRORLEVEL%
