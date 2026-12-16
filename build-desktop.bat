@echo off
rem ============================================================
rem  RustOcr desktop app (pure Rust / GPUI, no browser) - build and start
rem   1. Download models / onnxruntime.dll / pdfium.dll (first time only)
rem   2. cargo build --release -p rust-ocr-desktop
rem   3. Start target\release\rust-ocr-desktop.exe
rem  GPUI needs Rust 1.100 or later. This script installs the 1.100 toolchain with rustup
rem  (your default Rust is not changed) and builds with it.
rem  This file is kept ASCII-only so that cmd.exe reads it correctly.
rem ============================================================
setlocal
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo.
  echo [ERROR] cargo was not found. Install Rust from https://rustup.rs and reopen this window.
  goto :fail
)

echo.
echo === [1/3] Preparing Rust 1.100 (first time only, a few minutes) ===
where rustup >nul 2>nul
if errorlevel 1 (
  echo.
  echo [ERROR] rustup was not found. The desktop app needs Rust 1.100 or later.
  echo   Install Rust with rustup from https://rustup.rs and run this file again.
  goto :fail
)
rustup toolchain install 1.100 --profile minimal --no-self-update
if errorlevel 1 (
  echo.
  echo [ERROR] Could not install Rust 1.100. Check the network and run this file again.
  goto :fail
)

echo.
echo === [2/3] Fetching models and runtime DLLs ===
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\fetch-deps.ps1"
if errorlevel 1 goto :fail

echo.
echo === [3/3] cargo build --release -p rust-ocr-desktop (first build takes 5-15 minutes) ===
cargo +1.100 build --release -p rust-ocr-desktop
if errorlevel 1 (
  echo.
  echo [ERROR] cargo build failed. See the messages above.
  echo   If the message mentions fxc.exe or "Windows SDK", install the Windows SDK
  echo   ^(Visual Studio Installer - "Desktop development with C++" includes it^).
  goto :fail
)

echo.
echo === Done. Starting the desktop app ===
call "%~dp0run-desktop.bat"
goto :end

:fail
echo.
echo Build stopped. Fix the problem above and run build-desktop.bat again.
pause
exit /b 1

:end
endlocal
exit /b 0
