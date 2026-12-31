@echo off
rem Windows: double-click to run setup.
setlocal
cd /d "%~dp0.."
set "ARCH=x86_64"
if /i "%PROCESSOR_ARCHITECTURE%"=="ARM64" set "ARCH=aarch64"
if /i "%PROCESSOR_ARCHITEW6432%"=="ARM64" set "ARCH=aarch64"
set "SETUP=%CD%\bin\windows-%ARCH%\setup.exe"
rem ARM64 PCs can run the x64 build
if not exist "%SETUP%" set "SETUP=%CD%\bin\windows-x86_64\setup.exe"
if exist "%SETUP%" goto run
echo.
echo This folder doesn't contain the program, so there is nothing to install.
echo.
echo  1. Download the file whose name starts with "Minterface-v-" from
echo       https://github.com/ericotjo001/minterface/releases/latest
echo     Not "Source code", and not the green "Code" button.
echo  2. Right-click it and choose "Extract All". Don't start setup from inside the zip.
echo  3. Start installer-windows\setup.bat in the extracted folder.
echo.
echo If you did all that, your antivirus may have removed
echo bin\windows-x86_64\setup.exe. Look in its history.
echo.
pause
exit /b 1
:run
"%SETUP%" %*
rem success: the window closes by itself
if errorlevel 1 (echo. & pause)
