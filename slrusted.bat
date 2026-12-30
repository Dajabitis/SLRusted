@echo off
rem Builds and starts the server. "slrusted help" lists what else it can do.
where rust-script >nul 2>nul
if errorlevel 1 (
    echo This needs Rust, https://rustup.rs, and rust-script: cargo install rust-script
    pause
    exit /b 1
)
if "%~1"=="" (
    rust-script "%~dp0slrusted.rs" build-run
) else (
    rust-script "%~dp0slrusted.rs" %*
)
if errorlevel 1 pause
