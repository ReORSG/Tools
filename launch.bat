@echo off
setlocal
cd /d "%~dp0"
if errorlevel 1 exit /b 1

set "BUNDLED=%~dp0native\win32-%PROCESSOR_ARCHITECTURE%\tools-desktop.exe"
if exist "%BUNDLED%" goto :bundled

set "BUNDLED=%~dp0target\native-tools\bin\tools-desktop.exe"
if exist "%BUNDLED%" goto :bundled
echo Native Tools is not installed. Run setup-native.bat first.
exit /b 1

:bundled
"%BUNDLED%" %*
exit /b %ERRORLEVEL%
