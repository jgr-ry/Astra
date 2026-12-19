# Publicar versiones y actualizaciones

ASTRA se actualiza sola desde **Ajustes › Actualizaciones** (ADR 0010, 0017): al arrancar y cada 6 horas mira `latest.json` en las **[Releases de este repositorio](https://github.com/jgr-ry/Astra/releases)**:

```
https://github.com/jgr-ry/Astra/releases/latest/download/latest.json
```

Solo instala lo que va firmado con la clave de JoseGR. Se compila, se firma y se publica **desde el PC de JoseGR**: la clave que firma no sale de él (ni a GitHub ni a ningún otro sitio).

## Una sola vez

1. **La clave que firma**: `tools\release\new-update-key.cmd`. Crea `%USERPROFILE%\.tauri\astra-updater.key` (te pide una contraseña, dos veces) y escribe su parte pública y la dirección de `latest.json` en `crates/astra-app/updater.json`.
2. La misma clave pública va también en `crates/astra-app/tauri.conf.json` (`plugins.updater.pubkey`): `tauri build` comprueba con ella que firma bien. Un test (`release_checks`) avisa si no coinciden. Haz commit de los dos (solo llevan la parte pública).
3. **GitHub CLI** con sesión en el PC: `winget install GitHub.cli` y después `gh auth login` (con permiso para crear releases en `jgr-ry/Astra`).
4. **Guarda la clave y su contraseña en un sitio seguro** (un USB, un gestor de contraseñas): sin ellas, ninguna copia instalada podrá actualizarse más.

## Cada versión

1. Sube la versión en `package.json` (y `npm install --package-lock-only`) y en `Cargo.toml` (`[workspace.package]`), por ejemplo `0.6.1`.
2. Escribe sus novedades en `locales/es-ES.json`, `locales/en-US.json` y `locales/ca-ES.json`: `whatsNew.v0_6_1.1`, `.2`… (la versión con todo lo que no es letra o número cambiado por `_`). La isla las enseña una vez tras actualizar; también son las notas de la release. Un test falla si faltan.
3. Si cambiaron las dependencias, `python3 tools/release/licenses.py` (lista de componentes de código abierto y página de licencia del instalador; un test falla si está desfasada).
4. Sube todo a `main` en GitHub (`tools\dev\sync.cmd` desde la nube, o `git push`).
5. Ejecuta `tools\release\publish.cmd`. Comprueba que todo cuadra (la versión, la clave, `gh`, y que esta copia es exactamente la de `main` en GitHub), te pide la contraseña de la clave, compila el instalador firmado y crea la release **`v<versión>`** en `jgr-ry/Astra` con:
   - `ASTRA_<versión>_x64-setup.exe` y su firma `.sig`;
   - `latest.json` (lo que leen las copias instaladas);
   - las novedades en español e inglés como notas de la release.

   Informe en `.astra-dev\publish.log`; lo subido, en `.astra-dev\release\`.
6. GitHub Actions (`release.yml`) añade a esa misma release los paquetes de Linux (AppImage, .deb, .rpm).
7. Desde ese momento, las copias instaladas la ven en Ajustes › Actualizaciones, y en unas horas les sale sola en la isla.

## Probar una actualización

`tools\dev\installer-old.cmd` hace el mismo instalador con la versión `0.0.1` (sin firmar: no hace falta). Instálalo y, en Ajustes › Actualizaciones, *Buscar*: debe ofrecer la última publicada, descargarla, comprobar su firma, instalarla y volver a abrir ASTRA ya actualizada.

## Publicar desde GitHub (sin el PC)

También se publica empujando la rama `release` (`git push origin main:release`) o una etiqueta `v<versión>`: se usa la versión de `package.json` y `Cargo.toml`, y la etiqueta la crea GitHub si no existe. GitHub Actions (`release.yml`) compila en sus máquinas el instalador de Windows y los paquetes de Linux y crea la release con las novedades en español e inglés (`tools/release/notes.mjs`).

- **Con la clave en los secretos del repositorio** (*Settings › Secrets and variables › Actions*: `TAURI_SIGNING_PRIVATE_KEY` con el contenido de `%USERPROFILE%\.tauri\astra-updater.key`, y `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` con su contraseña), el instalador sale firmado y con `latest.json`: las copias instaladas se actualizan solas, igual que con `publish.cmd`.
- **Sin ellos**, la release es para descargarla a mano (sin `latest.json`): ninguna copia instalada se actualiza con ella.

Una release hecha desde el PC con `publish.cmd` no se toca: el workflow solo le añade los paquetes de Linux.
