@echo off
setlocal
powershell.exe -NoProfile -File "%~dp0install-windows.ps1"
if errorlevel 1 (
  echo Installation could not finish. You can still use START-DORMANT.cmd without installing.
)
pause
