@echo off
rem ASTRA - compila, firma y publica esta version (te pide la contrasena de la clave).
cd /d "%~dp0..\.."
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0publish.ps1" %*
pause
