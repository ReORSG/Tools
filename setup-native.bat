@echo off
setlocal
cd /d "%~dp0" || exit /b 1

where git >nul 2>&1 || (
    echo Install Git for Windows and reopen the terminal.
    exit /b 1
)
where cargo >nul 2>&1 || (
    echo Install Rust 1.89 or newer and reopen the terminal.
    exit /b 1
)

git submodule update --init -- SceneLogic GameLogic || exit /b 1
set "TOOLS_BUILD_DIR=%~dp0target\tools-build-%RANDOM%-%RANDOM%"
mkdir "%TOOLS_BUILD_DIR%" || exit /b 1
cargo install --path desktop --locked --force --root "%~dp0target\native-tools" --target-dir "%TOOLS_BUILD_DIR%"
set "TOOLS_INSTALL_RESULT=%ERRORLEVEL%"
cargo clean --manifest-path desktop/Cargo.toml --target-dir "%TOOLS_BUILD_DIR%"
if errorlevel 1 exit /b 1
if not "%TOOLS_INSTALL_RESULT%"=="0" exit /b %TOOLS_INSTALL_RESULT%
echo Setup complete. Run launch.bat to start Tools.
