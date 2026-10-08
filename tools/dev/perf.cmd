@echo off
rem ASTRA - CPU y memoria en reposo (ASTRA y su WebView2). Resultado en .astra-dev\perf.log
cd /d "%~dp0..\.."
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0perf.ps1" %*
timeout /t 5 >nul
