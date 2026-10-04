@echo off
rem ASTRA - formato, lint, tests y build de release. Resultado en .astra-dev\check.log
cd /d "%~dp0..\.."
if not exist .astra-dev mkdir .astra-dev
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0check.ps1"
echo.
echo Terminado. Informe en .astra-dev\check.log
timeout /t 5 >nul
