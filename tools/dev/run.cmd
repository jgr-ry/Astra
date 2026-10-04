@echo off
rem ASTRA - (re)lanza el build de release (tools\dev\check.cmd lo genera)
cd /d "%~dp0..\.."
if not exist target\release\astra.exe (
  echo No hay build. Ejecuta antes tools\dev\check.cmd
  timeout /t 5 >nul
  exit /b 1
)
taskkill /im astra.exe /f >nul 2>&1
start "" "target\release\astra.exe"
