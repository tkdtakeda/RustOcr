@echo off
rem Check whether the GPU (DirectML, e.g. Intel Iris Xe) makes OCR faster on this PC.
rem Usage: drag and drop one or more images (png/jpg/pdf/tif) onto this file,
rem        or run it and type the path.
rem The result (with the text read by each mode) is saved to gpu-check.txt in this folder.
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
if not "%~1"=="" goto :run
set /p IMG=Image file path (you can drag the file into this window): 
set IMG=%IMG:"=%
if "%IMG%"=="" goto :eof
echo Checking. This takes 1-3 minutes per image...
"%EXE%" --gpu-check "%~dp0gpu-check.txt" "%IMG%"
goto :done
:run
echo Checking. This takes 1-3 minutes per image...
"%EXE%" --gpu-check "%~dp0gpu-check.txt" %*
:done
echo.
pause
