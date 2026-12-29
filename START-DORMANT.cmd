@echo off
setlocal
cd /d "%~dp0"
if not exist "dormant.exe" (
  echo DORMANT executable is missing. Extract the entire downloaded ZIP first.
  pause
  exit /b 1
)
"%~dp0dormant.exe"
if errorlevel 1 (
  echo.
  echo DORMANT stopped with an error. The message above explains what happened.
  pause
)
