@echo off
rem Start RustOcr and record how long each step takes (for speed checks).
rem The log is written to debug-log.txt in this folder. Send that file when reporting.
setlocal
cd /d "%~dp0"
set RUST_LOG=rust_ocr=debug
set EXE=
if exist "%~dp0target\release\rust-ocr.exe" set EXE=%~dp0target\release\rust-ocr.exe
if exist "%~dp0dist\RustOcr\rust-ocr.exe" if not defined EXE set EXE=%~dp0dist\RustOcr\rust-ocr.exe
if not defined EXE (
  echo rust-ocr.exe was not found. Run build.bat first.
  pause
  goto :eof
)
echo Using %EXE%
echo Logging to %~dp0debug-log.txt
echo Read one page in the browser, then close this window.
"%EXE%" > "%~dp0debug-log.txt" 2>&1
