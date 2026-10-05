@echo off
rem ASTRA - abre Ajustes (arranca ASTRA si no esta abierto)
cd /d "%~dp0..\.."
start "" "target\release\astra.exe" --settings
