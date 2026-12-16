@echo off
rem Start RustOcr (no browser). Files dropped on this .bat are added.
rem For a speed log, use run-debug.bat instead.
setlocal
cd /d "%~dp0"
set EXE=
if exist "%~dp0target\release\RustOcr.exe" set EXE=%~dp0target\release\RustOcr.exe
if exist "%~dp0dist\RustOcr\RustOcr.exe" if not defined EXE set EXE=%~dp0dist\RustOcr\RustOcr.exe
if not defined EXE (
  echo RustOcr.exe was not found. Run build.bat first.
  pause
  goto :eof
)
start "" "%EXE%" %*
