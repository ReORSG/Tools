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

set "TOOLS_SOURCE_REVISION="
for /f %%H in ('git rev-parse --verify HEAD') do set "TOOLS_SOURCE_REVISION=%%H"
if not defined TOOLS_SOURCE_REVISION exit /b 1

set "TOOLS_SUBMODULE_OPTION=--init"
set "TOOLS_CARGO_OPTION="
if /i "%~1"=="--offline" (
    set "TOOLS_SUBMODULE_OPTION=--no-fetch"
    set "TOOLS_CARGO_OPTION=--offline"
)
git submodule update %TOOLS_SUBMODULE_OPTION% -- SceneLogic GameLogic || goto :install_failed
set "TOOLS_BUILD_DIR=%~dp0target\tools-build-%RANDOM%-%RANDOM%"
mkdir "%TOOLS_BUILD_DIR%" || exit /b 1
cargo install %TOOLS_CARGO_OPTION% --path desktop --locked --force --root "%~dp0target\native-tools" --target-dir "%TOOLS_BUILD_DIR%"
set "TOOLS_INSTALL_RESULT=%ERRORLEVEL%"
cargo clean --manifest-path desktop/Cargo.toml --target-dir "%TOOLS_BUILD_DIR%"
if errorlevel 1 exit /b 1
if not "%TOOLS_INSTALL_RESULT%"=="0" goto :install_failed
>"%~dp0target\native-tools\source-revision.txt" echo %TOOLS_SOURCE_REVISION%
if errorlevel 1 exit /b 1
echo Setup complete. Run launch.bat to start Tools.
exit /b 0

:install_failed
if defined TOOLS_CARGO_OPTION echo Automatic offline update failed. Run setup-native.bat to fetch missing dependencies.
exit /b 1
