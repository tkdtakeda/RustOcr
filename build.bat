@echo off
rem ============================================================
rem  RustOcr (pure Rust / GPUI, no browser) - build and start
rem   1. Prepare Rust 1.100 with rustup (your default Rust is not changed)
rem   2. Download models / onnxruntime.dll / pdfium.dll (first time only)
rem   3. Build with the 1.100 cargo
rem   4. Assemble dist\RustOcr (copy that folder to run on other PCs), then start
rem  This file is kept ASCII-only so that cmd.exe reads it correctly.
rem  Note: never put a :label inside an "if (...)" block (cmd cannot parse it).
rem ============================================================
setlocal
cd /d "%~dp0"

echo.
echo === [1/4] Preparing Rust 1.100 (first time only, a few minutes) ===
where rustup >nul 2>nul
if errorlevel 1 goto :no_rustup
rustup toolchain install 1.100 --profile minimal --no-self-update
if errorlevel 1 goto :no_install

rem Use the 1.100 cargo/rustc directly: the "cargo" on PATH may not be the rustup one
rem (then "cargo +1.100" does not work).
set "CARGO_EXE="
set "RUSTC="
for /f "delims=" %%i in ('rustup which --toolchain 1.100 cargo') do set "CARGO_EXE=%%i"
for /f "delims=" %%i in ('rustup which --toolchain 1.100 rustc') do set "RUSTC=%%i"
if not defined CARGO_EXE goto :no_toolchain
if not defined RUSTC goto :no_toolchain
echo   cargo: %CARGO_EXE%

echo.
echo === [2/4] Fetching models and runtime DLLs ===
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\fetch-deps.ps1"
if errorlevel 1 goto :fail

echo.
echo === [3/4] Building RustOcr (first build takes 5-15 minutes) ===
"%CARGO_EXE%" build --release -p rust-ocr-desktop
if errorlevel 1 goto :build_failed

echo.
echo === [4/4] Assembling dist\RustOcr ===
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\make-dist.ps1"
if errorlevel 1 goto :fail

echo.
echo === Done. Starting RustOcr ===
echo   Next time: run.bat  (or dist\RustOcr\RustOcr.bat on other PCs)
call "%~dp0run.bat"
endlocal
exit /b 0

:no_rustup
echo.
echo [ERROR] rustup was not found. RustOcr needs Rust 1.100 or later.
echo   1. Install Rust with rustup-init.exe from https://rustup.rs
echo      (it also guides you to install Visual Studio Build Tools - C++).
echo   2. Close this window, open a new one, and run this file again.
goto :fail

:no_install
echo.
echo [ERROR] Could not install Rust 1.100. Check the network and run this file again.
goto :fail

:no_toolchain
echo.
echo [ERROR] Could not find cargo/rustc of Rust 1.100 via "rustup which".
echo   Run "rustup self update" and run this file again.
goto :fail

:build_failed
echo.
echo [ERROR] cargo build failed. See the messages above.
echo   If the message mentions fxc.exe or "Windows SDK", install the Windows SDK
echo   from Visual Studio Installer - "Desktop development with C++" includes it.
goto :fail

:fail
echo.
echo Build stopped. Fix the problem above and run build.bat again.
pause
endlocal
exit /b 1
