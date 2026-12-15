@echo off
rem ============================================================
rem  RustOcr build script (Windows)
rem   1. Download models / onnxruntime.dll / pdfium.dll (first time only)
rem   2. cargo build --release
rem   3. Assemble dist\RustOcr (copy this folder to run on other PCs)
rem  Messages in Japanese are printed by the PowerShell scripts.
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
echo === [1/3] Fetching models and runtime DLLs ===
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\fetch-deps.ps1"
if errorlevel 1 goto :fail

echo.
echo === [2/3] cargo build --release (first build takes several minutes) ===
cargo build --release
if errorlevel 1 (
  echo.
  echo [ERROR] cargo build failed. See the messages above.
  goto :fail
)

echo.
echo === [3/3] Assembling dist\RustOcr ===
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\make-dist.ps1"
if errorlevel 1 goto :fail

echo.
echo === Done ===
echo   Start : run.bat  (or dist\RustOcr\RustOcr.bat)
echo.
choice /c YN /t 15 /d N /m "Start RustOcr now"
if errorlevel 2 goto :end
call "%~dp0run.bat"
goto :end

:fail
echo.
echo Build stopped. Fix the problem above and run build.bat again.
pause
exit /b 1

:end
endlocal
exit /b 0
