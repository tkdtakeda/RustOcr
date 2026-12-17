@echo off
rem ============================================================
rem  RustOcr (pure Rust / GPUI, no browser) - build and start
rem   1. Prepare Rust 1.100 with rustup (your default Rust is not changed)
rem   2. Download models / onnxruntime.dll / pdfium.dll (first time only)
rem   3. Build with the 1.100 cargo (your global Cargo settings are not used)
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
rem Build with a Cargo home of its own, from a folder outside your user folder,
rem so that Cargo settings made for other projects or tools (for example a
rem "replace crates-io with a local vendor folder" or "offline" setting in
rem %USERPROFILE%\.cargo\config.toml) do not apply. Those settings are not changed.
rem The first build downloads the crates into this Cargo home once.
set "CARGO_HOME=%LOCALAPPDATA%\RustOcr\cargo-home"
set "CARGO_TARGET_DIR=%~dp0target"
set "CARGO_NET_OFFLINE=false"
set "CARGO_BUILD_TARGET="
if not exist "%CARGO_HOME%" mkdir "%CARGO_HOME%"
echo   Cargo home for RustOcr: %CARGO_HOME%
pushd "%SystemDrive%\"
"%CARGO_EXE%" build --release -p rust-ocr-desktop --manifest-path "%~dp0Cargo.toml"
set "BUILD_RESULT=%ERRORLEVEL%"
popd
if not "%BUILD_RESULT%"=="0" goto :build_failed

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
echo   If it says crates could not be downloaded, check the network or proxy
echo   (crates.io and static.crates.io must be reachable), then run this file again.
echo   If the message mentions fxc.exe or "Windows SDK", install the Windows SDK
echo   from Visual Studio Installer - "Desktop development with C++" includes it.
goto :fail

:fail
echo.
echo Build stopped. Fix the problem above and run build.bat again.
pause
endlocal
exit /b 1
