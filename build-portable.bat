@echo off
setlocal EnableExtensions
REM Build Windows portable package for ImageSelector.
REM Usage: build-portable.bat
REM Output: dist\ImageSelector-portable\ImageSelector.exe and dist\ImageSelector-portable-win64.zip

set "ROOT=%~dp0"
set "APP=%ROOT%app"

where npm.cmd >nul 2>&1
if errorlevel 1 (
  echo [ERROR] npm.cmd not found in PATH.
  echo Install Node.js or add npm to PATH, then retry.
  exit /b 1
)

echo ==^> tauri build (release)
pushd "%APP%"
call npm.cmd run tauri build
if errorlevel 1 goto :build_fail
popd

set "EXE=%APP%\src-tauri\target\release\app.exe"
if not exist "%EXE%" goto :no_exe

set "DIST=%ROOT%dist"
set "PORTABLE=%DIST%\ImageSelector-portable"
set "ZIP=%DIST%\ImageSelector-portable-win64.zip"

if not exist "%PORTABLE%" mkdir "%PORTABLE%"
copy /Y "%EXE%" "%PORTABLE%\ImageSelector.exe" >nul

if exist "%ZIP%" del /F /Q "%ZIP%"

pushd "%PORTABLE%"
tar -a -cf "%ZIP%" ImageSelector.exe
if errorlevel 1 goto :zip_fail
popd

echo.
echo Portable folder: %PORTABLE%
echo Zip package:     %ZIP%
dir /b "%PORTABLE%"
echo.
echo Done.
exit /b 0

:build_fail
popd
echo [ERROR] tauri build failed
exit /b 1

:no_exe
echo [ERROR] Release exe not found:
echo   %EXE%
exit /b 1

:zip_fail
popd
echo [ERROR] zip failed
exit /b 1
