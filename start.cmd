@echo off
cd /d "%~dp0"
if not exist "target\release\slrusted.exe" (
  echo Build the server first: cargo build --release -p slrusted
  pause
  exit /b 1
)
"target\release\slrusted.exe" %*
if errorlevel 1 pause
