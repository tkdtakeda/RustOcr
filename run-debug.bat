@echo off
rem Start RustOcr and record how long each step takes (for speed checks).
rem The log is written to debug-log.txt in this folder. Send that file when reporting.
setlocal
cd /d "%~dp0"
set RUST_LOG=rust_ocr=debug
set RUST_OCR_LOG=%~dp0debug-log.txt
set EXE=
if exist "%~dp0target\release\RustOcr.exe" set EXE=%~dp0target\release\RustOcr.exe
if exist "%~dp0dist\RustOcr\RustOcr.exe" if not defined EXE set EXE=%~dp0dist\RustOcr\RustOcr.exe
if not defined EXE (
  echo RustOcr.exe was not found. Run build.bat first.
  pause
  goto :eof
)
echo Using %EXE%
echo Logging to %~dp0debug-log.txt
echo Read one page in RustOcr, then close the RustOcr window.
"%EXE%" %*
echo Done. The log is in debug-log.txt
pause
