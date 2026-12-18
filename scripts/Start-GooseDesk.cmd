@echo off
setlocal
cd /d "%~dp0"
if not exist "%~dp0goosedesk-server.exe" (
  echo GooseDesk executable is missing. Extract the entire ZIP first.
  pause
  exit /b 1
)
if not exist "%~dp0web\index.html" (
  echo The web folder is missing. Extract the entire ZIP first.
  pause
  exit /b 1
)
if not defined LOCALAPPDATA set "LOCALAPPDATA=%USERPROFILE%\AppData\Local"
if not exist "%LOCALAPPDATA%\GooseDesk" mkdir "%LOCALAPPDATA%\GooseDesk"
set "GOOSEDESK_DB_PATH=%LOCALAPPDATA%\GooseDesk\workspace.sqlite"
set "GOOSEDESK_WEB_DIR=%~dp0web"
set "GOOSEDESK_PORT=4318"
start "GooseDesk" "%~dp0goosedesk-server.exe"
powershell.exe -NoProfile -Command "$u='http://127.0.0.1:4318/'; for($i=0;$i -lt 20;$i++){try { $r=Invoke-RestMethod -Uri ($u+'api/workspace') -TimeoutSec 1; if($r.PSObject.Properties['revision'] -and $r.PSObject.Properties['projects']){Start-Process $u;exit 0} } catch {}; Start-Sleep -Milliseconds 250 }; exit 1"
if errorlevel 1 (
  echo GooseDesk did not respond. See the server window for the error.
  pause
)
