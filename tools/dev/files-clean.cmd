@echo off
rem ASTRA - quita la captura y la descarga de prueba que dejo files.cmd
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0files.ps1" -Clean
