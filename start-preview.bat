@echo off
setlocal EnableExtensions
REM Start local preview for prototype\index.html (Python 3 on PATH).
REM Usage: start-preview.bat   then open http://127.0.0.1:8765/

set "ROOT=%~dp0"
set "PORT=8765"
set "WEB=%ROOT%prototype"

where python >nul 2>&1
if errorlevel 1 (
  echo [ERROR] python not found in PATH.
  exit /b 1
)

REM Stop any process already listening on PORT
for /f "tokens=5" %%P in ('netstat -ano ^| findstr ":%PORT%" ^| findstr "LISTENING"') do (
  taskkill /PID %%P /F >nul 2>&1
)

echo Starting preview on http://127.0.0.1:%PORT%/ ...
start "" /B python -m http.server %PORT% --bind 127.0.0.1 --directory "%WEB%"

ping -n 2 127.0.0.1 >nul
start "" "http://127.0.0.1:%PORT%/"
echo Done. If the browser did not open, visit http://127.0.0.1:%PORT%/
exit /b 0
