@echo off
rem ASTRA - comprueba lo que Windows permite en este PC (solo lee; no cambia ni envia nada)
rem y lo deja en .astra-dev\probe.log
cd /d "%~dp0..\.."
if not exist .astra-dev mkdir .astra-dev
if not exist target\release\astra.exe (
  echo No hay build. Ejecuta antes tools\dev\check.cmd
  timeout /t 5 >nul
  exit /b 1
)
start "" /wait "target\release\astra.exe" --probe "%CD%\.astra-dev\probe.log"
