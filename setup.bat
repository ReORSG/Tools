@echo off
setlocal EnableExtensions
cd /d "%~dp0"
if errorlevel 1 goto :failure

rem Python 3.11+ is required, regardless of any existing Python 3.9 install.
set "PY_SELECTOR="
where py >nul 2>&1
if not errorlevel 1 (
    for %%V in (3 3.14 3.13 3.12 3.11) do (
        if not defined PY_SELECTOR (
            py -%%V -c "import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)" >nul 2>&1
            if not errorlevel 1 set "PY_SELECTOR=-%%V"
        )
    )
)
if defined PY_SELECTOR goto :found_python

rem Some installations have python.exe but no Windows Python launcher.
where python >nul 2>&1
if not errorlevel 1 (
    python -c "import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)" >nul 2>&1
    if not errorlevel 1 set "PY_SELECTOR=python"
)
if not defined PY_SELECTOR (
    echo Python 3.11 or newer was not found.
    echo Install Python 3.11+ from https://www.python.org/downloads/
    echo Then run setup.bat again. Existing Python 3.9 can remain installed.
    echo Installed versions can be inspected with: py -0p
    goto :failure
)

:found_python
set "VENV_DIR=%~dp0.venv"
set "VENV_PYTHON=%VENV_DIR%\Scripts\python.exe"
if not exist "%VENV_DIR%" goto :create_venv
if not exist "%VENV_PYTHON%" goto :replace_venv
"%VENV_PYTHON%" -c "import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)" >nul 2>&1
if errorlevel 1 goto :replace_venv
goto :install

:replace_venv
echo The existing .venv is incompatible or incomplete.
echo This may happen when .venv was created with Python 3.9.
echo A backup will be kept. No project or asset files will be deleted.
choice /C YN /N /M "Back up old .venv and create a new one? [Y/N] "
if errorlevel 2 goto :failure
set "BACKUP_NAME=.venv_previous_%RANDOM%%RANDOM%"
ren "%VENV_DIR%" "%BACKUP_NAME%"
if errorlevel 1 (
    echo Could not rename the old .venv. Close processes using it and retry.
    goto :failure
)
echo Original virtual environment backed up as %BACKUP_NAME%

:create_venv
echo Creating Python 3.11+ isolated environment in .venv ...
if "%PY_SELECTOR%"=="python" (
    python -m venv "%VENV_DIR%"
) else (
    py %PY_SELECTOR% -m venv "%VENV_DIR%"
)
if errorlevel 1 goto :failure

:install
if not exist "%VENV_PYTHON%" goto :failure
"%VENV_PYTHON%" -c "import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)" >nul 2>&1
if errorlevel 1 (
    echo A supported Python version is required inside .venv.
    goto :failure
)
echo Installing required Python packages ...
"%VENV_PYTHON%" -m pip install --disable-pip-version-check -r "%~dp0requirements.txt"
if errorlevel 1 goto :failure
"%VENV_PYTHON%" -c "import webview, PIL"
if errorlevel 1 goto :failure

echo Setup complete. Run .venv\Scripts\python.exe launch.py to start the WebView version.
exit /b 0

:failure
echo Setup failed. See the message above.
exit /b 1
