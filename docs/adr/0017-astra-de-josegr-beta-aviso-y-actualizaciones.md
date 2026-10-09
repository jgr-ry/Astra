# ADR 0017 — Ronda G: ASTRA de JoseGR, la beta para amigos, el aviso antes de empezar y las actualizaciones completas

- Estado: aceptada (9 oct 2026). Plan y registro: [`docs/dev/plan-ronda-g.md`](../dev/plan-ronda-g.md).
- Contexto: Jose pidió que el proyecto sea suyo del todo (sin la licencia MIT ni menciones a terceros), un "Acerca de" con lo que es suyo, una beta para pasar a amigos, el sistema de actualizaciones completo publicando en su repositorio público `jgr-ry/ASTRA-UPDATES`, el instalador nuevo listo, la privacidad y la seguridad muy concretas, y en el setup un aviso antes de usar la app de todo lo que hace y de que nada se guarda en internet.
- Decisiones de Jose: del código que se adaptó de otro proyecto, **solo el aviso de licencia obligatorio**, como un componente más; versión **0.3.0-beta.1**; licencia **de uso personal, aceptada al instalar**; en Acerca de, **su GitHub y ASTRA-UPDATES**.

## De quién es ASTRA (G-1, G-5, G-7, G-8)

- `LICENSE`: licencia de uso propia, en español e inglés: © 2026 JoseGR, todos los derechos reservados; instalar y usar gratis para uso personal; sin copiar, repartir (se pasa el enlace oficial), vender, modificar ni descompilar sin permiso; beta "tal cual"; los datos, como dice la página de privacidad. El instalador la enseña y hay que aceptarla (`bundle/LICENSE.txt`, UTF-16 para NSIS, generado desde `LICENSE`; un test comprueba que son el mismo texto).
- Autor, editor y copyright **JoseGR** en Cargo, npm y el instalador (que ahora se registra en Windows con editor "JoseGR"). Nadie tenía instalado el editor anterior, así que el cambio no deja instalaciones huérfanas.
- **Componentes de código abierto**: las librerías con las que se compila ASTRA (Tauri, SolidJS, tokio, windows-rs… 445 en total) llevan licencias (MIT, Apache-2.0, ISC, BSD, Unicode, MPL…) que obligan a incluir su aviso al repartir el programa. `tools/release/licenses.py` genera `crates/astra-app/licenses/open-source.txt` con cada componente que va dentro (Windows y Linux), su licencia y su aviso; Acerca de lo enseña y el instalador lo deja junto al programa. Un test falla si falta una dependencia de `Cargo.lock` o de `package.json`. Ahí está también el aviso MIT del código adaptado, la única mención que queda (obligatoria mientras quede código suyo); no hay ninguna otra en el código, la documentación ni la app.
- No es asesoramiento legal: es lo que piden esas licencias tal como están escritas.

## Acerca de

Logo, ASTRA, versión con la etiqueta **Beta**, una línea de qué es, "Creado por JoseGR" con el copyright y su GitHub, "Descargas y novedades" (ASTRA-UPDATES), la compilación (commit y fecha, de `build.rs`) y el sistema (Windows 10/11 con su build, o Linux), enlaces a Privacidad y a Actualizaciones, la licencia de uso y los componentes de código abierto (se cargan al abrirlos).

## El aviso antes de empezar (G-2, G-9)

- En una instalación nueva: idioma → **aviso** → el setup de siempre. A quien ya tenía ASTRA, el aviso solo, una vez.
- **Hasta aceptarlo no arranca nada**: ni la gota, ni la música, ni los agentes, ni las integraciones, ni la búsqueda de actualizaciones; solo la ventana del setup (`setup::gate`). Cerrarla cierra ASTRA. Aceptar escribe `state/consent.json` (versión del aviso y fecha) y **reinicia ASTRA**, que arranca por el camino normal y sigue el setup donde iba. Si el aviso cambia de contenido, sube `CONSENT_VERSION` y se vuelve a pedir.
- El texto es **honesto**: ASTRA no tiene servidor, ni cuentas, ni telemetría, y lo que guarda se queda en el PC; **pero** el chat, las integraciones, el tiempo, los calendarios, las actualizaciones y el móvil sí envían algo, solo al usarlos y solo al servicio elegido, y lo dice uno por uno. "Nada sale de tu PC" no sería verdad.
- Las frases salen de una auditoría del código (red, disco, lo que se lee, lo que recibe la IA), con su archivo y línea; la página de Privacidad y seguridad usa las mismas.

## Privacidad y seguridad

Lo esencial (sin servidor, nada a JoseGR, sin telemetría ni anuncios, solo actualizaciones firmadas); una tabla de **qué sale del PC** (función, a dónde, qué se envía, cuándo: chat, IA de respaldo, búsqueda web de Claude, acciones de la IA, integraciones, tiempo, calendarios, actualizaciones, móvil, inicio de sesión de OpenRouter); otra de **qué se queda** (qué, dónde, cuánto tiempo); qué mira en el PC; seguridad (claves que la ventana nunca ve, firmas, el canal de los agentes, el móvil, programas que nunca se abren, permisos de la IA, enlaces); y cómo borrarlo todo. En Linux, con sus rutas y su llavero.

## Actualizaciones completas (G-3, G-4)

| Pieza | Cómo |
|---|---|
| Dónde | `https://raw.githubusercontent.com/jgr-ry/ASTRA-UPDATES/main/latest.json` (en la compilación: `updater.json`). Instaladores en `releases/<versión>/` del mismo repositorio. Sin GitHub Releases: así basta un `git push`, que ya funciona en el PC de Jose (no hace falta GitHub CLI). |
| Cuándo | 45 s después de arrancar y **cada 6 horas** por el reloj real (un PC que durmió mira al despertar), si "Buscar sola" está encendido (de serie). La gota avisa una vez por versión. |
| Betas | Orden semver: `0.3.0-beta.1` < `beta.2` < `beta.10` < `rc.1` < `0.3.0`. "Qué hay de nuevo" también (antes ignoraba lo de después del guion). Claves `whatsNew.v0_3_0_beta_1`. |
| Instalar | Descarga con su propio límite (20 min), firma comprobada contra la clave pública, instalador de NSIS en pasivo, ASTRA se reinicia. Antes de cerrarse: avisos de Windows devueltos, registro guardado y la limpieza del plugin (icono de bandeja). Las descargas viejas de `%TEMP%` se borran al arrancar. |
| Errores | Sin conexión / el servidor no dio una versión válida / no hay versión para este sistema / firma no válida / no se pudo instalar. |
| Publicar | `tools\release\publish.cmd` en el PC (pide la contraseña de la clave): compila y firma; copia instalador, firma y `NOTES.md`; escribe `latest.json`, `index.json`, la página `README.md` y `LICENSE` en `.astra-dev\ASTRA-UPDATES`; `git commit` y `git push`. Comprueba antes que la versión es la misma en npm y Cargo, que la clave pública coincide en los dos sitios y que esa versión no está publicada. Probado de punta a punta con PowerShell 7 contra una copia local del repositorio. |
| Probar | `tools\dev\installer-old.cmd`: el mismo instalador con versión 0.0.1, que se actualiza a la publicada. |

## Arreglos de la revisión para la beta

Ver `docs/dev/QA.md`, defectos 109–125: el CLI no firmaba sin la clave pública en `tauri.conf.json`; `publish.ps1` no podía leer los catálogos; Windows 10 sin Mica dejaba Ajustes y el setup transparentes; los avisos de Windows ocultos no volvían al desinstalar; "Iniciar con Windows" se perdía al reinstalar a mano; el setup no cabía en pantallas pequeñas; OneDrive llenaba Archivos de capturas viejas; y más.

## Fuera de esta ronda

Sistema de licencias (claves de activación), firma de código con certificado: sin ella SmartScreen avisa y, en un Windows 11 recién instalado con **Smart App Control** activado, Windows puede **bloquear** ASTRA sin opción de abrirla; publicar Linux desde el PC.
