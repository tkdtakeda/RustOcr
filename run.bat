@echo off
rem Start RustOcr. The browser opens automatically.
rem Close the black console window (or use the quit button in the app) to stop it.
setlocal
cd /d "%~dp0"
if exist "%~dp0dist\RustOcr\rust-ocr.exe" (
  start "RustOcr" "%~dp0dist\RustOcr\rust-ocr.exe"
  goto :eof
)
if exist "%~dp0target\release\rust-ocr.exe" (
  start "RustOcr" "%~dp0target\release\rust-ocr.exe"
  goto :eof
)
echo rust-ocr.exe was not found. Run build.bat first.
pause
