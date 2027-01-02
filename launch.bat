@echo off
setlocal
cd /d "%~dp0"
if errorlevel 1 exit /b 1

set "BUNDLED=%~dp0native\win32-%PROCESSOR_ARCHITECTURE%\tools-desktop.exe"
if exist "%BUNDLED%" goto :bundled

set "BUNDLED=%~dp0target\native-tools\bin\tools-desktop.exe"
set "TOOLS_REVISION_FILE=%~dp0target\native-tools\source-revision.txt"
set "TOOLS_SOURCE_REVISION="
for /f %%H in ('git rev-parse --verify HEAD 2^>nul') do set "TOOLS_SOURCE_REVISION=%%H"
if not defined TOOLS_SOURCE_REVISION goto :no_source
set "TOOLS_INSTALLED_REVISION="
if exist "%TOOLS_REVISION_FILE%" set /p TOOLS_INSTALLED_REVISION=<"%TOOLS_REVISION_FILE%"
if exist "%BUNDLED%" if /i "%TOOLS_INSTALLED_REVISION%"=="%TOOLS_SOURCE_REVISION%" goto :bundled

echo Updating Native Tools from the current checkout...
call "%~dp0setup-native.bat" --offline
if errorlevel 1 exit /b 1
if exist "%BUNDLED%" goto :bundled

:no_source
if exist "%BUNDLED%" goto :bundled
echo Native Tools is not installed. Run setup-native.bat first.
exit /b 1

:bundled
"%BUNDLED%" %*
exit /b %ERRORLEVEL%
