@echo off
rem Start the RustOcr desktop app (no browser). Files dropped on this .bat are added.
rem Set RUST_LOG=info before starting to write rust-ocr-desktop.log next to this file.
setlocal
cd /d "%~dp0"
if exist "%~dp0target\release\rust-ocr-desktop.exe" (
  start "" "%~dp0target\release\rust-ocr-desktop.exe" %*
  goto :eof
)
echo rust-ocr-desktop.exe was not found. Run build-desktop.bat first.
pause
