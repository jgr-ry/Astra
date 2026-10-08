# Plan — décima ronda (ronda E)

> Estado: **terminado** (8 oct 2026). Aprobado por Jose: notch en cada pantalla elegida, versiones en un repo público solo para versiones. Decisiones y resultado: ADR 0015; registro de ejecución al final.

## Qué pidió Jose

Temporizador/pomodoro; notificaciones rehechas (que salte solo la nueva, la lista entera en la gota, pulsar para abrir); al pulsar el notch, la música si suena (configurable); notch en las pantallas que elija; "Qué hay de nuevo" tras actualizar; batería Bluetooth; capturas con texto; volumen por app; móvil ↔ PC con LocalSend (activable); próximo evento del calendario; el tiempo; descargas terminadas; actualizaciones y rendimiento; "mejorarlo todo mucho más".

## Investigado (8 oct 2026)

| Pieza | Cómo | Estado |
|---|---|---|
| Abrir la app de una notificación | `AppInfo.AppUserModelId` → `shell:AppsFolder\<AUMID>` (ya usado por "abrir app"). Activar el toast original: **no hay API** | Viable, no documentado → sonda |
| Quitar una notificación de Windows | `RemoveNotification` (ya lo usa la ×) | ✅ |
| Volumen por app | `IAudioSessionManager2` → sesiones → `ISimpleAudioVolume` (como EarTrumpet); micro: `IAudioEndpointVolume` de `eCapture` | ✅ documentado |
| Batería Bluetooth | Propiedad en caché `{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2` (la que enseña Configuración); **sin API pública**. Linux: `org.bluez.Battery1` | Viable, no documentado → sonda |
| Capturas | Carpeta `FOLDERID_Screenshots` (Recortes guarda solo por defecto) | ✅ |
| Texto de una captura | `Windows.Media.Ocr` (lo usa PowerToys sin paquete; la doc dice que pide identidad) | Contradictorio → sonda |
| Arrastrar hacia fuera | `drag` 2.1.1 (CrabNebula, MIT/Apache), en el hilo principal | Viable → sonda en la ventana transparente |
| LocalSend | Protocolo v2.2: multicast `224.0.0.167:53317`, HTTPS autofirmado con **mTLS**, huella = SHA-256 del DER en hex mayúsculas; el iPhone solo recibe con la app delante | Viable (riesgo: mTLS) |
| Tiempo | Open-Meteo (`/v1/forecast`, geocoding), gratis no comercial, atribución CC BY obligatoria | ✅ |
| Calendario | Enlace iCal secreto (Google) o publicado (Outlook); `icalendar` 0.17 + `rrule` 0.14 + `chrono-tz`; excepciones `RECURRENCE-ID` a mano; TZID de Windows por comprobar | Viable |
| Actualizaciones | Updater ya hecho; GitHub solo sirve descargas sin token desde un **repo público**; se puede compilar, firmar y publicar desde el PC con `gh` | Falta decidir dónde |

## Fases (en orden de riesgo; cada una: tests en la nube → `check.cmd` en el PC → prueba en vivo)

| # | Fase | Tamaño | Verificación |
|---|---|---|---|
| 0 | **Sondas en el PC** (una build): arrastre desde la gota, OCR en español, batería BT de sus dispositivos, abrir la app de cada notificación, nombres de los monitores | S | `tools\dev\probe.cmd` → `.astra-dev\probe.log` |
| 1 | **Notificaciones**: aviso de una sola (icono, app, título, texto; Abrir · × · "Ver todas (N)"), lista agrupada por app, pulsar = abrir su app y quitarla, silenciar app desde la tarjeta, "Borrar todo". Ajuste "Al llegar: solo la nueva · la lista · no abrir". **Clic en el notch**: la música si suena (ajuste) | M | vitest (router, banner), en vivo con una notificación real |
| 2 | **Temporizador**: página con 5/10/15/25 min, personalizado y pomodoro (25/5, largo 15 cada 4); cuenta atrás en el notch; No molestar opcional; sonido y aviso al acabar; acciones en la paleta. Estado en Rust (`astra-core::timer`, testeado) | M | cargo test, en vivo |
| 3 | **Sonido**: página con volumen general, micro silenciado y cada app con su volumen y silencio (sondeo solo con la página abierta). **Bluetooth** en Sistema con aviso de batería baja (si la sonda lo confirma) | M | en vivo: bajar Spotify sin tocar el resto |
| 4a | **Archivos**: página con lo reciente (capturas, descargas, del móvil), aviso al llegar, vigilancia de las dos carpetas (`notify`), lista en `state/files.json` | M | cargo test (filtros de descarga), en vivo |
| 4b | Copiar texto (OCR), Copiar imagen, Preguntar a la IA, Mostrar, **arrastrar fuera** | M | en vivo: arrastrar a Discord/Explorador |
| 5a | **Hoy** (sustituye a Reloj, misma id): hora, fecha, **tiempo** (ciudad elegida en Ajustes, Open-Meteo, atribución) | S | tests del parser, en vivo |
| 5b | **Calendario**: hasta 3 enlaces iCal (secretos en el Administrador de credenciales), próximos eventos, aviso N min antes, en el notch "en 8 min" | M | tests con feeds de Google y Outlook de muestra |
| 6a | **LocalSend recibir**: Funciones › Móvil (apagado por defecto), anuncio, servidor HTTPS 53317 con certificado propio, tarjeta Aceptar/Rechazar, PIN opcional, guarda en Descargas\ASTRA | L | en vivo con el iPhone de Jose |
| 6b | **LocalSend enviar**: "Enviar al móvil" desde Archivos o soltando en la gota; huella del móvil comprobada | M | en vivo |
| 7 | **Pantallas del notch**: espejos por monitor elegido (E-9) | M/L | en vivo con sus dos monitores |
| 8 | **Novedades** (`state/version.json`, aviso y página), versión 0.2.0, **publicación** (E-10) y **rendimiento** (`tools\dev\perf.cmd`: CPU y memoria de ASTRA + WebView2 en reposo, con la gota abierta y con música; antes y después) | M | perf.log antes/después; actualización real 0.2.0 → 0.2.1 |
| 9 | Repaso, ADR 0015, QA, README, Linux en la nube, estado del proyecto | M | check.cmd, vitest, cargo test, clippy 1.99 |

## Decisiones

| # | Decisión | Elegido | Por qué |
|---|---|---|---|
| E-1 | Dónde vive cada cosa en la gota | Páginas nuevas **Temporizador**, **Sonido**, **Archivos**; **Hoy** sustituye a Reloj; Bluetooth dentro de **Sistema** | Una página = un trabajo; se pueden ocultar y ordenar como las demás |
| E-2 | Precedencia al pulsar | Permiso/pregunta de un agente → música si suena (ajuste) → aviso → orden del usuario | Lo que bloquea a un agente nunca se esconde |
| E-3 | Pulsar una notificación | Abre su app (solo si su id está en la lista de Inicio) y la quita de ASTRA y de Windows (como hace Windows al pulsar un aviso) | Seguro: nada de rutas `shell:` arbitrarias |
| E-4 | Detectar capturas | Carpeta de Capturas, no el portapapeles | Documentado; el portapapeles no distingue una captura |
| E-5 | LocalSend | Apagado por defecto, HTTPS + aceptar cada envío, PIN opcional, nunca abre lo recibido solo | Abre un puerto en la red de casa |
| E-6 | Calendario | Enlace iCal guardado como secreto; sin OAuth | Sin contraseñas ni cuentas; el enlace es una credencial |
| E-7 | Tiempo | Ciudad elegida (no la ubicación del PC) | Sin permisos de ubicación |
| E-9 | Notch en varias pantallas | Uno en cada pantalla elegida (ventanas espejo ligeras que solo pintan el notch cerrado); el panel se abre en la que se pulse | Elegido por Jose |
| E-10 | Publicar versiones | Repo público `jgr-ry/astra-releases` solo con instaladores; compilar, firmar y publicar desde el PC (la clave no sale de él) | Elegido por Jose |
| E-8 | Si una sonda falla | La función queda fuera y se dice; para OCR, el respaldo es "Preguntar a la IA" (solo al pulsar) | No inventar funcionalidades |

## Siempre / Nunca

- Siempre: cada función nueva se apaga del todo en Funciones (sin sondeo, red ni escuchas); textos en los dos idiomas; tests en el core; sonidos nuevos en "Qué suena"; lo de red, desde Rust.
- Nunca: ejecutar lo recibido; abrir puertos con LocalSend apagado; enviar la ubicación; guardar el enlace del calendario o el PIN en claro; inyectarse en juegos; cambiar ajustes del sistema.

## Fuera de esta ronda

Bandeja general de archivos, imágenes en el portapapeles, texto seleccionado → IA, varias conversaciones, uso del plan de Claude y Gemini CLI, FPS en juegos, cambiar la salida de audio, ocultar el aviso de volumen de Windows, LocalSend con el iPhone en segundo plano, elegir pantalla en Wayland, OCR en Linux.

## Progreso

| Fase | Estado | Commit |
|---|---|---|
| 0 | hecha: OCR es-ES ✅, carpetas ✅ (`KF_FLAG_DONT_VERIFY`), sesiones de audio ✅, nombres de monitores ✅, notificaciones ✅; **Bluetooth ❌** (el DualSense no da batería a Windows: fuera, E-8) | b9fbc9d |
| 1 | hecha y probada en vivo (aviso de una, lista por app, abrir, silenciar; clic → música) | 5a2a03e |
| 2 | hecha y probada en vivo (1 min, anillo en el notch, la gota se abre al acabar) | c41aab1, 131e26d |
| 3 | hecha y probada en vivo (Steam 48 % y vuelta a 100 %); sin Bluetooth | 131e26d |
| 4a/4b | hecha y probada en vivo: capturas y descargas llegan (QA 83–84), copiar texto (69 caracteres), arrastrar al Bloc de notas | 622a01e, 1364f67, 6ae1cba, 2002025, fd3db69, 438bdb8 |
| 5a/5b | hecha y probada en vivo: búsqueda de ciudad, tiempo de Sevilla, calendario público de festivos ("Día de la Hispanidad"); QA 85 | 2002025, fd3db69 |
| 6a/6b | hecha; probada en Linux contra LocalSend 1.18.2 en los dos sentidos (QA 86); en Windows, la sonda TLS (QA 87: el certificado ya no pide tarjeta inteligente) | 438bdb8, fa2054e, b3ba94a |
| 7 | hecha y probada en vivo con sus dos pantallas (`chosen`, copias nativas del notch) | dcc5918 |
| 8 | hecha y probada (novedades al arrancar; perf: 0,11 % CPU, 264 MB privada); publicar lo hace Jose (clave y contraseña) | f454a61 |
| 9 | ADR 0015, QA, README, M2, registro | bab03d1 y siguientes |

## Registro de ejecución

- **Hecho**: fases 0–9 (tabla de arriba). Versión 0.2.0.
- **Cambios sobre el plan**: la batería Bluetooth quedó fuera (E-8: el mando de Jose no da la batería a Windows). LocalSend con el TLS del sistema (no `ring`, que no compila en la comprobación cruzada): la huella del móvil se comprueba en su primera respuesta, no en el saludo. El certificado se escribe a mano tras ver que `CertCreateSelfSignCertificate` pedía una tarjeta inteligente (QA 87). Enviar a un móvil con PIN, sin hacer. **Pomodoro quitado** después, a petición de Jose ("me parece inútil"): el temporizador queda como cuenta atrás (ADR 0015).
- **Pendiente de Jose**: probar el móvil con su iPhone (encender Móvil en Funciones y aceptar el aviso del Firewall en "Redes privadas"); crear la clave de versiones (`tools\release\new-update-key.cmd`) y publicar 0.2.0 (`tools\release\publish.cmd`, que crea `jgr-ry/astra-releases`); elegir su ciudad y sus calendarios en Ajustes › Hoy.
- **Pruebas**: Rust 251 tests (en Linux), UI 130 (vitest), clippy Linux y Windows (1.99), `check.cmd` en el PC; en vivo en Windows (QA, ronda ADR 0015) y en Linux contra el CLI de LocalSend 1.18.2.
