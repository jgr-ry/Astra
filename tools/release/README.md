# Publicar versiones y actualizaciones

ASTRA se actualiza desde **Ajustes › Actualizaciones** (ADR 0010). Las versiones se publican en un repositorio **público solo para las versiones**, `jgr-ry/astra-releases` (ADR 0015): el código sigue en el repositorio privado y allí solo van el instalador, su firma y `latest.json`. Se compila, se firma y se publica **desde tu PC**: la clave que firma no sale de él.

## Una sola vez

1. **GitHub CLI** con tu sesión: instálalo desde <https://cli.github.com> y ejecuta `gh auth login`.
2. **La clave que firma**: `tools\release\new-update-key.cmd`. Crea `%USERPROFILE%\.tauri\astra-updater.key` (te pide una contraseña) y escribe su parte pública y la dirección de `latest.json` (`https://github.com/jgr-ry/astra-releases/releases/latest/download/latest.json`) en `crates/astra-app/updater.json`. **Guarda la clave y la contraseña en un lugar seguro**: sin ellas ninguna copia instalada podrá actualizarse más. Haz commit de `updater.json` (solo lleva la parte pública).

## Cada versión

1. Sube la versión en `package.json` (de ahí la toma ASTRA) y en `Cargo.toml` (`[workspace.package]`), y escribe sus novedades en `locales/*.json` (`whatsNew.v0_2_0.1`, `.2`…): la gota las enseña una vez tras actualizar y son también las notas de la versión.
2. Ejecuta `tools\release\publish.cmd`. Comprueba que todo está listo, crea `jgr-ry/astra-releases` si no existe (te lo pregunta), te pide la contraseña de la clave, compila el instalador firmado y publica la versión con el instalador, su `.sig` y `latest.json`.
3. Desde ese momento, las copias instaladas la ven en Ajustes › Actualizaciones (y, si lo tienen activado, la buscan solas al arrancar y la gota avisa).

La primera versión con servidor de actualizaciones (0.2.0) hay que instalarla a mano: las anteriores no sabían dónde buscar.

## GitHub Actions (opcional)

`release.yml` también puede compilar y firmar (Windows y Linux) si subes la clave como secreto del repositorio privado:

```
gh secret set TAURI_SIGNING_PRIVATE_KEY < %USERPROFILE%\.tauri\astra-updater.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
```

Sin estos secretos `release.yml` crea paquetes sin firmar y sin `latest.json`. Con ellos, la clave sí sale de tu PC (a los secretos de GitHub): por eso lo recomendado es publicar desde el PC.

`latest.json` ofrece el instalador NSIS en Windows y la AppImage en Linux; quien instaló con `.deb`/`.rpm` actualiza con su paquete.
