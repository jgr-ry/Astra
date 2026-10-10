# Publicar versiones y actualizaciones

ASTRA se actualiza sola desde **Ajustes › Actualizaciones** (ADR 0010, 0017): al arrancar y cada 6 horas mira `latest.json` en el repositorio público de JoseGR **[`jgr-ry/ASTRA-UPDATES`](https://github.com/jgr-ry/ASTRA-UPDATES)**, y solo instala lo que va firmado con su clave. El código sigue en el repositorio privado; en `ASTRA-UPDATES` solo van los instaladores, sus firmas, las novedades, `latest.json` y la página de descargas. Se compila, se firma y se publica **desde el PC de JoseGR**: la clave que firma no sale de él.

## Una sola vez

1. **La clave que firma**: `tools\release\new-update-key.cmd`. Crea `%USERPROFILE%\.tauri\astra-updater.key` (te pide una contraseña, dos veces) y escribe su parte pública y la dirección de `latest.json` (`https://raw.githubusercontent.com/jgr-ry/ASTRA-UPDATES/main/latest.json`) en `crates/astra-app/updater.json`.
2. La misma clave pública va también en `crates/astra-app/tauri.conf.json` (`plugins.updater.pubkey`): `tauri build` comprueba con ella que firma bien. Un test (`release_checks`) avisa si no coinciden. Haz commit de los dos (solo llevan la parte pública).
3. **Guarda la clave y su contraseña en un sitio seguro** (un USB, un gestor de contraseñas): sin ellas, ninguna copia instalada podrá actualizarse más.

## Cada versión

1. Sube la versión en `package.json` (y `npm install --package-lock-only`) y en `Cargo.toml` (`[workspace.package]`), por ejemplo `0.3.0-beta.2`; las betas van en orden (`beta.1` < `beta.2` < … < `0.3.0`).
2. Escribe sus novedades en `locales/es-ES.json` y `locales/en-US.json`: `whatsNew.v0_3_0_beta_2.1`, `.2`… (la versión con todo lo que no es letra o número cambiado por `_`). La gota las enseña una vez tras actualizar; también son las notas de la versión. Un test falla si faltan.
3. Si cambiaron las dependencias, `python3 tools/release/licenses.py` (lista de componentes de código abierto y página de licencia del instalador; un test falla si está desfasada).
4. Ejecuta `tools\release\publish.cmd`. Comprueba que todo cuadra, te pide la contraseña de la clave, compila el instalador firmado y lo sube con `git push` a `ASTRA-UPDATES`:
   - `releases/<versión>/ASTRA_<versión>_x64-setup.exe` (+ `.sig`) y `releases/<versión>/NOTES.md`;
   - `latest.json` (lo que leen las copias instaladas), `index.json` (todas las versiones) y `README.md` (la página de descargas), y `LICENSE`.
   Informe en `.astra-dev\publish.log`; el repositorio, clonado en `.astra-dev\ASTRA-UPDATES`.
5. Desde ese momento, las copias instaladas la ven en Ajustes › Actualizaciones, y en unas horas les sale sola en la gota.

## Probar una actualización

`tools\dev\installer-old.cmd` hace el mismo instalador con la versión `0.0.1` (sin firmar: no hace falta). Instálalo y, en Ajustes › Actualizaciones, *Buscar*: debe ofrecer la última publicada, descargarla, comprobar su firma, instalarla y volver a abrir ASTRA ya actualizada.

## Linux y GitHub Actions

`publish.cmd` publica solo Windows. `release.yml` (GitHub Actions) compila el instalador de Windows y los paquetes de Linux como **builds de prueba, sin firmar**: ninguna copia instalada los ve, porque todas leen solo `ASTRA-UPDATES`. No le des la clave a GitHub: se publica desde tu PC o no se publica.
