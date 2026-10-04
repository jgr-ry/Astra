@echo off
rem ASTRA - comprueba las herramientas de desarrollo y escribe el informe en .astra-dev\env.txt
cd /d "%~dp0..\.."
if not exist .astra-dev mkdir .astra-dev
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0check-env.ps1" > ".astra-dev\env.txt" 2>&1
echo Informe escrito en .astra-dev\env.txt
timeout /t 3 >nul
