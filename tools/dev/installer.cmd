@echo off
rem ASTRA - compila el instalador de Windows en este PC (el que se sube a la release de GitHub).
rem Informe en .astra-dev\installer.log; el instalador y lo que lleva dentro, en .astra-dev\installer\
cd /d "%~dp0..\.."
if not exist .astra-dev mkdir .astra-dev
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0installer.ps1" %*
echo.
echo Terminado. Informe en .astra-dev\installer.log
timeout /t 5 >nul
