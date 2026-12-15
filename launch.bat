@echo off
setlocal
cd /d "%~dp0"
if errorlevel 1 goto :failure

set "VENV_PYTHON=%~dp0.venv\Scripts\python.exe"
if not exist "%VENV_PYTHON%" goto :setup_prompt
rem Check the interpreter version, not only whether imports succeed.
"%VENV_PYTHON%" -c "import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)" >nul 2>&1
if errorlevel 1 goto :setup_prompt
"%VENV_PYTHON%" -c "import webview, PIL" >nul 2>&1
if errorlevel 1 goto :setup_prompt
goto :run

:setup_prompt
echo No valid Python 3.11+ environment was found for this tool.
echo If only Python 3.9 is installed, install Python 3.11+ first.
echo Setup creates a tool-specific environment in .venv.
echo Downloading dependencies may require an internet connection.
choice /C YN /N /M "Set up or repair this tool now? [Y/N] "
if errorlevel 2 goto :cancel
call "%~dp0setup.bat"
if errorlevel 1 goto :failure

:run
"%VENV_PYTHON%" "%~dp0launch.py" %*
if errorlevel 1 goto :failure
exit /b 0

:cancel
echo Setup cancelled. Run setup.bat when ready.
pause
exit /b 1

:failure
echo Launch failed. See the message above.
pause
exit /b 1
