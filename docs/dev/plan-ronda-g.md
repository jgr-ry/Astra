# Plan — duodécima ronda (ronda G): ASTRA de JoseGR, beta para amigos y actualizaciones completas

> Estado: **aprobado** (9 oct 2026). Jose eligió: el código de terceros adaptado → **solo su aviso obligatorio** (en la lista de componentes de código abierto) y ninguna otra mención; versión **0.3.0-beta.1**; licencia **de uso personal, aceptada en el instalador**; en Acerca de, **su GitHub y ASTRA-UPDATES**.

## Qué pidió Jose

- Que el proyecto deje de mencionar la licencia MIT y el proyecto de terceros del que se adaptó código: ASTRA es de JoseGR, con todos los derechos.
- "Acerca de" con lo que es nuestro: autor JoseGR, versión, derechos, más información.
- Una **beta** para pasar a amigos: revisar todo, arreglar, dejarla lo más completa posible.
- **Sistema de actualizaciones completo**, integrado en la app, publicando en su repo público `jgr-ry/ASTRA-UPDATES` (control total).
- El **instalador nuevo** listo al acabar.
- **Privacidad y seguridad** ampliadas y muy concretas.
- En el setup, **antes de usar la app**, una pantalla de aviso: qué hace ASTRA, qué datos toca, que nada se guarda en internet.

## Investigado (9 oct 2026)

| Pieza | Qué hay | Consecuencia |
|---|---|---|
| Licencia de ASTRA | `LICENSE` MIT (© JoseGR) | Pasa a propietaria: "© 2026 JoseGR. Todos los derechos reservados" (+ condiciones de la beta) |
| Código de terceros adaptado | Comentarios en 17 archivos dicen que son adaptados de un proyecto MIT de terceros: relé `astra-hook`, tubería de agentes, ganchos de Claude Code, reglas de sesiones, consultas de GitHub, endpoints de integraciones, formato de mensajes a Claude, muelles (`spring.ts`/`motion.rs`), estilos de ventana y cursor, arrastrar archivos, SID/propietario del proceso, sondeo de clic | Su licencia MIT **obliga** a llevar su aviso mientras quede código suyo. Quitar el aviso sin quitar el código sería incumplirla. Dos salidas: reescribir esas partes con código propio y comprobarlo contra el suyo, o dejar solo su aviso en la lista de componentes de terceros |
| Librerías (Tauri, SolidJS, tokio, windows-rs…) | MIT / Apache-2.0; **hoy "Acerca de" no las lista** | Sus licencias exigen incluir sus avisos al repartir el programa: una lista de "Componentes de código abierto" generada en cada build (como hacen todas las apps). No afecta a que ASTRA sea de JoseGR |
| `jgr-ry/ASTRA-UPDATES` | Público, un commit (LICENSE MIT). Desde la nube no hay acceso de escritura | Se publica desde el PC con `git push` (ya funciona allí; no hace falta GitHub CLI): `latest.json` e instaladores servidos por `raw.githubusercontent.com` |
| Clave de firma | Sin crear (`updater.json` vacío) | La crea Jose en su PC y **teclea él la contraseña** (nunca sale de su PC): 2 momentos al final de la ronda |
| Instalador | `publisher` "jgr-ry", sin copyright ni página de licencia | Editor "JoseGR", copyright, página de licencia; como nadie lo tiene instalado aún, cambiar el editor ahora no rompe nada |
| Setup | 6 pasos, saltable | Paso obligatorio de aviso tras el idioma |

## Fases (riesgo primero; cada una: tests en la nube → `check.cmd` en el PC → en vivo)

| # | Fase | Verificación |
|---|---|---|
| 0 | Sondas: versión `0.3.0-beta.1` con NSIS (instalador en el PC); página de licencia en UTF-8 | `installer.log`; instalador abierto |
| 1 | Proyecto de terceros fuera: su aviso de licencia (obligatorio) pasa a la lista de componentes de código abierto; ninguna otra mención (código, README, docs, ADR, arquitectura, documentos del proyecto) | `grep -i` de su nombre: solo en la lista generada |
| 2 | Propiedad: `LICENSE` propietaria, autor en Cargo/npm/instalador, página de licencia en el instalador, lista de componentes de código abierto generada, "Acerca de" ampliado | test de la lista; capturas |
| 3 | Aviso en el setup (obligatorio antes de usar ASTRA; también una vez a quien ya la tenía) + Privacidad y seguridad ampliada, sacada del código (qué hay en el PC, qué sale y a dónde, qué nunca hace) | tests; auditoría de cada afirmación contra el código |
| 4 | Actualizaciones completas: `ASTRA-UPDATES`, búsqueda al arrancar y cada 6 h, notas de la versión, progreso, instalar y reiniciar, versiones beta, `publish.cmd` por `git push`, página de descargas del repo | tests; prueba de punta a punta en el PC (una 1.0.0-beta.0 instalada se actualiza sola a la beta publicada) |
| 5 | Revisión de toda la app para la beta (textos, errores, primer arranque en un PC limpio) y arreglos | defectos en `QA.md` |
| 6 | Versión beta, novedades, ADR 0017, README, publicar e instalador listo | instalador en `ASTRA-UPDATES` |

## Decisiones

| # | Decisión | Elegido | Por qué |
|---|---|---|---|
| G-1 | Avisos de librerías | Se quedan, en "Componentes de código abierto" | Lo exigen sus licencias; no hacen a ASTRA menos de JoseGR |
| G-2 | Texto del aviso del setup | Honesto: ASTRA no tiene servidor ni cuenta ni telemetría y guarda todo en el PC; lo que sale, solo al usar esa función y al servicio elegido (IA, integraciones, tiempo, calendarios, actualizaciones) | "Nada sale de tu PC" no sería verdad con el chat o las integraciones |
| G-3 | Dónde se publica | `ASTRA-UPDATES` por `git push` | Funciona ya en el PC sin instalar nada |
| G-4 | Contraseña de la clave | La teclea Jose | La clave no sale de su PC |
| G-5 | Código de terceros adaptado | Solo su aviso de licencia, como un componente más | Elegido por Jose: no toca código que funciona |
| G-6 | Versión | 0.3.0-beta.1 (después beta.2…, y 0.3.0) | Elegido por Jose |
| G-7 | Licencia | Propietaria de uso personal (instalar y usar; no copiar, modificar, vender ni redistribuir; sin garantía), en español e inglés, aceptada en el instalador | Elegido por Jose |
| G-8 | Contacto | "Creado por JoseGR", github.com/jgr-ry, github.com/jgr-ry/ASTRA-UPDATES | Elegido por Jose |
| G-9 | Aviso antes de usar | Sin aceptarlo no arranca nada (ni la gota ni ningún servicio); al aceptar, ASTRA se reinicia y arranca normal. Cerrar el aviso sin aceptar cierra ASTRA | Lo más simple que cumple "antes de abrir la app"; usa el arranque normal |

## Siempre / Nunca

- Siempre: textos en español e inglés; cada afirmación de privacidad comprobada en el código; la beta no se reparte hasta que la actualización de punta a punta funcione en el PC; datos de Jose apartados con copia en las pruebas y devueltos.
- Nunca: quitar avisos de licencia que se deban llevar; prometer en el aviso algo que el código no cumple; firmar fuera del PC de Jose.

## Fuera de esta ronda

Sistema de licencias (claves de activación), firma de código con certificado (SmartScreen seguirá avisando), macOS.

## Progreso

| Fase | Estado | Commit |
|---|---|---|
| 0–3 | hecho | `49866d5` |
| 4 | hecho; el lado de Windows de la prueba de punta a punta, pendiente (abajo) | `49866d5`, `fc3dda6`, `1732747`, `64e1569` |
| 5 | hecho (QA 109–127) | `49866d5`, `fc3dda6`, `64e1569` |
| 6 | hecho: **0.3.0-beta.1 publicada** en `ASTRA-UPDATES` el 10 oct 2026 | `fc3dda6`, `64e1569` |

## Registro de ejecución

- Nube: `cargo fmt`, `clippy -D warnings` (Linux y Windows, 1.99), 261 tests, `tsc`, 131 de vitest; Linux en vivo (aviso, setup, Ajustes, Acerca de, Privacidad). PC: `check.cmd` OK en `fc3dda6`.
- Publicar en el PC, tres intentos: (1) la clave pública no estaba en `tauri.conf.json` → ahora va en los dos sitios y `new-update-key.cmd` la escribe en ambos (`1732747`); (2) Windows PowerShell 5 cortaba el script con la primera línea de git en stderr, y el guion de node llevaba comillas dobles (QA 126–127, `64e1569`; reproducido y probado con PowerShell 7 imitando a la 5); (3) **RESULT: OK**: Jose tecleó la contraseña, compiló, firmó y `git push` a `ASTRA-UPDATES` (`1170938`).
- Comprobado desde fuera: `latest.json` en `raw.githubusercontent.com` dice 0.3.0-beta.1; el instalador (7,3 MB) se descarga de su enlace público y su firma (minisign, prehash BLAKE2b) es válida con la clave pública de `updater.json`, para las dos entradas de plataforma; página de descargas, `index.json`, `NOTES.md` y `LICENSE` (la de ASTRA en lugar de la MIT con la que se creó el repositorio).
- Desviación: en el PC alguien había quitado a mano el aviso de licencia del código adaptado y puesto "ASTRA, MIT" en `licenses.py`. Jose eligió mantener el aviso (G-5); sus copias editadas quedan en `.astra-dev\copia-editada\`.
- Pendiente: la prueba de punta a punta en Windows (`installer-old.cmd` → 0.0.1 instalada → se actualiza sola a 0.3.0-beta.1). Necesita que Jose diga que sí: se instala encima de su ASTRA y hay que aceptar la licencia y el aviso en su nombre. Hasta entonces, la actualización está probada con el plugin en Linux, con la firma real comprobada y con `publish.ps1` contra una copia local, pero no instalando en Windows.
