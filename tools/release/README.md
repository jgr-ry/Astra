# Publicar versiones y actualizaciones

ASTRA se actualiza desde **Ajustes › Actualizaciones** (ADR 0010). Para que una versión publicada pueda instalarse sola hacen falta tres cosas, una sola vez:

1. **La clave que firma** — en tu PC, con `tools\release\new-update-key.cmd`. Crea `%USERPROFILE%\.tauri\astra-updater.key` (te pide una contraseña) y escribe su parte pública y la dirección de `latest.json` en `crates/astra-app/updater.json`. Guarda la clave y la contraseña en un lugar seguro: sin ellas ninguna copia instalada podrá actualizarse más.
2. **Que GitHub Actions firme** — sube la clave privada y su contraseña como secretos del repositorio:
   ```
   gh secret set TAURI_SIGNING_PRIVATE_KEY < %USERPROFILE%\.tauri\astra-updater.key
   gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
   ```
   Sin estos secretos `release.yml` funciona igual que antes, sin firmar y sin `latest.json`.
3. **Un sitio público para las descargas** — la dirección por defecto es `https://github.com/jgr-ry/Astra/releases/latest/download/latest.json`, que solo funciona si el repositorio es público (o con un repositorio público solo para las *releases*, o cualquier servidor `https://` que sirva `latest.json` y los paquetes).

## Cada versión

1. Sube la versión en `package.json` (de ahí la toma ASTRA) y en `Cargo.toml` (`[workspace.package]`).
2. Etiqueta y sube: `git tag v0.2.0 && git push --tags`.
3. `release.yml` crea una *release* en borrador con el instalador de Windows, la AppImage, el `.deb`, el `.rpm` y `latest.json`.
4. Revisa las notas (puedes editar `notes` de `latest.json`) y **publica** la *release*: desde ese momento las copias instaladas la ven.

`latest.json` ofrece el instalador NSIS en Windows y la AppImage en Linux; quien instaló con `.deb`/`.rpm` actualiza con su paquete.
