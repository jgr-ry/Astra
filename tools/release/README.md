# Publicar una versión

ASTRA mira al arrancar y cada 6 horas cuál es la última **[release de este repositorio](https://github.com/jgr-ry/Astra/releases)**. Si es más nueva que la instalada, descarga su instalador y se actualiza sola (ADR 0024). No hay claves, contraseñas ni secretos: basta con tener acceso a la cuenta de GitHub.

## A mano, desde la web

1. Ten el instalador: `tools\dev\installer.cmd` lo compila y lo deja en `.astra-dev\installer\`.
2. En GitHub: **Releases › Draft a new release**.
3. **Tag**: `v` y la versión, por ejemplo `v0.6.5`. Tiene que ser la misma versión que la del instalador.
4. Escribe las novedades y arrastra `ASTRA_<versión>_x64-setup.exe`. El nombre debe llevar `setup` y acabar en `.exe`.
5. **Publish release**, sin marcar *pre-release*. Espera a que el archivo termine de subir antes de publicar.

## Desde GitHub Actions

`git push origin main:release`: GitHub compila el instalador de Windows y los paquetes de Linux y crea la release con las novedades de `locales/*.json`.

## Antes de cada versión

1. Sube el número en `package.json` (y `npm install --package-lock-only`) y en `Cargo.toml` (`[workspace.package]`).
2. Escribe las novedades en `locales/es-ES.json`, `en-US.json` y `ca-ES.json`: `whatsNew.v0_6_5.1`, `.2`… Un test falla si faltan.
3. Si cambiaron las dependencias: `python tools/release/licenses.py`.

## Detalles

- Si la etiqueta dice una versión y el instalador lleva otra, ASTRA lo intenta sola una vez y no más: así no se reinicia sin parar. Se puede instalar igual desde *Ajustes › Actualizaciones*.
- Las copias 0.6.4 y anteriores usan el sistema antiguo (con firma): hay que instalar encima, a mano, una versión 0.6.5 o posterior **una vez**.
- Quien pueda publicar en este repositorio puede actualizar todas las copias: ten activada la verificación en dos pasos de GitHub.
- Para probarlo: `tools\dev\installer-old.cmd` hace un instalador con la versión 0.0.1. Instálalo y pulsa *Buscar actualizaciones*.
