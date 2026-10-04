@echo off
rem ASTRA - exporta la rama main de este PC a .astra-dev\from-pc.bundle (para sincronizar con Claude)
cd /d "%~dp0..\.."
if not exist .astra-dev mkdir .astra-dev
git bundle create .astra-dev\from-pc.bundle main > .astra-dev\export.log 2>&1
echo exit %errorlevel% >> .astra-dev\export.log
