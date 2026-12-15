@echo off
rem Check whether the GPU (DirectML, e.g. Intel Iris Xe) makes OCR faster on this PC.
rem Usage: drag and drop an image (png/jpg/pdf/tif) onto this file, or run it and type the path.
rem The result is shown here and saved to gpu-check.txt in this folder.
setlocal
cd /d "%~dp0"
set EXE=
if exist "%~dp0target\release\rust-ocr.exe" set EXE=%~dp0target\release\rust-ocr.exe
if exist "%~dp0dist\RustOcr\rust-ocr.exe" if not defined EXE set EXE=%~dp0dist\RustOcr\rust-ocr.exe
if not defined EXE (
  echo rust-ocr.exe was not found. Run build.bat first.
  pause
  goto :eof
)
set IMG=%~1
if "%IMG%"=="" set /p IMG=Image file path (you can drag the file into this window): 
set IMG=%IMG:"=%
if "%IMG%"=="" goto :eof
echo Checking. This takes about 1 minute...
"%EXE%" --gpu-check "%IMG%" "%~dp0gpu-check.txt"
echo.
pause
