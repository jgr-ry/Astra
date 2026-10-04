@echo off
rem ASTRA - aplica los commits preparados (.astra-dev\astra.bundle) y los sube a GitHub
cd /d "%~dp0..\.."
if not exist .astra-dev mkdir .astra-dev
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0sync.ps1"
echo.
echo Terminado. Informe en .astra-dev\sync.log
timeout /t 8 >nul
