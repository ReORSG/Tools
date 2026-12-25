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
cargo build --release --locked --manifest-path desktop/Cargo.toml || exit /b 1
echo Setup complete. Run launch.bat to start Tools.
