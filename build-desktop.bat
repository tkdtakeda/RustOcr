@echo off
rem ============================================================
rem  RustOcr desktop app (pure Rust / GPUI, no browser) - build and start
rem   1. Download models / onnxruntime.dll / pdfium.dll (first time only)
rem   2. cargo build --release -p rust-ocr-desktop
rem   3. Start target\release\rust-ocr-desktop.exe
rem  Rust 1.100 is installed automatically by rustup (rust-toolchain.toml).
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
echo === [1/2] Fetching models and runtime DLLs ===
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\fetch-deps.ps1"
if errorlevel 1 goto :fail

echo.
echo === [2/2] cargo build --release -p rust-ocr-desktop (first build takes 5-15 minutes) ===
cargo build --release -p rust-ocr-desktop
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
