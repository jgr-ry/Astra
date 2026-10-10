# Plan — decimotercera ronda (ronda H): notificaciones que no llegan, revisión y 0.3.0-beta.2

> Estado: **ejecutado** (10 oct 2026); publicación de beta.2 pendiente de Jose. Jose: "me están reportando que hay notificaciones que a los usuarios no les están llegando, como por ejemplo las de Discord. Revisa todo en busca de fallos y mejora cosas que puedas de código. Mejora más la app cuanto puedas y cuando esté lista para subir la update avísame". Control total; sin preguntas pendientes (las decisiones, abajo, con su porqué).

## Investigado (10 oct 2026)

| Pieza | Qué hay | Consecuencia |
|---|---|---|
| Discord en Windows | Usa los avisos nativos de Windows (Electron → `ToastGeneric`, así que ASTRA los lee bien), **pero a los 5 s los quita él mismo del centro de notificaciones** (`setTimeout(close, 5e3)` → `ToastNotificationHistory.Remove`; comprobado en el código de Electron y en la investigación pública `jmjd/discord-notification-persistence`). Discord no pone el nombre del servidor ni agrupa en Windows: es cosa suya | ASTRA solo enseñaba lo que Windows tiene en ese instante (lectura cada 1,5 s): el aviso de Discord aparecía y desaparecía a los pocos segundos; con "No abrir" ni se veía. Lo mismo pasa con webs que cierran sus avisos (WhatsApp Web, etc.) |
| Lectura de avisos | Solo el binding `ToastGeneric`; otros (plantillas antiguas `ToastText02`, apps .NET viejas) se tiraban en silencio | Se lee cualquier binding con texto |
| Permiso retirado | Si el usuario quita el permiso en Windows, el hilo deja de leer pero la lista anterior sigue en la gota | Se vacía al momento |
| Actualizar y fallar | `goodbye` llamaba a `cleanup_before_exit`, que **oculta todas las ventanas** y quita la bandeja; si el instalador no arranca (Smart App Control, `%TEMP%` limpiado), ASTRA seguía viva pero invisible y sin bandeja | Solo se quita la bandeja antes de ceder al instalador; si falla, vuelve |
| Desinstalar | El gancho `PREUNINSTALL` de Tauri corre **antes** de cerrar ASTRA (plantilla `installer.nsi` 2.10.1, líneas 779 y 783): los banners se devolvían con ASTRA aún viva | Los banners se devuelven en `POSTUNINSTALL`, desde la copia del exe, con ASTRA ya cerrada |
| Iniciar con Windows | Si el usuario lo apaga en el Administrador de tareas, Windows no borra `Run`: lo marca en `Explorer\StartupApproved\Run` (byte 0 impar = apagado). ASTRA decía "encendido" y `keep_autostart` nunca lo respetaba | Se lee esa marca; encender desde ASTRA la borra (como hace Configuración) |
| Revisión por áreas (5 revisores: plataforma, app, núcleo, UI, relé/instalador) | 28 defectos sostenidos tras comprobarlos en el código (QA 128–155) y las mejoras baratas que el usuario nota | Todos corregidos en esta ronda, con test cuando el comportamiento se aísla |

## Fases (riesgo primero; cada una: tests en la nube → `check.cmd` en el PC)

| # | Fase | Verificación |
|---|---|---|
| 1 | **Notificaciones**: ASTRA conserva lo que llegó mientras miraba aunque la app lo quite enseguida (Discord); lo que el usuario quita en Windows más tarde desaparece también; cualquier binding con texto; lista vacía al retirar el permiso; icono que falló se reintenta; borrar en ASTRA refresca al momento | tests de `merge` (núcleo puro); Linux no aplica; PC: aviso de Discord se queda hasta descartarlo |
| 2 | **Defectos de la revisión** (QA 128–155): actualizar-y-fallar, desinstalar, Iniciar con Windows, `pactl` en español, `plain_command` con `&` en la ruta, relé comparado por contenido, búsqueda de archivos cuadrática, `%+1`, `vcp_` sin tapar, callback de OpenRouter sin `state`, nombres con bidi, temporizador en dos cerrojos, adjuntos bajo cerrojo, comandos del setup antes del aviso, tarjeta de acción colgada, progreso de la actualización al cambiar de página, "Otra respuesta" + Escape, paleta con fila fantasma, dos dispositivos de audio distintos, `HWND` reciclado, `release.yml` con firma en CI | test por defecto donde se aísla; `tsc`, vitest, clippy, `cargo test` |
| 3 | **Mejoras**: "Buscar" espera en vez de "ocupado"; `QUNS_APP` cuenta como presentación; apps sin duplicar por id; `MAX_TOKENS` 8192; el chat solo baja solo si estabas abajo; "hace 3 min" se actualiza; Escape vacía la búsqueda de Ajustes; sin burbuja vacía tras Detener; relectura tras descartar. Descartadas tras leer el código: "apagar Música congela Ajustes" (soltar el observador solo manda `Stop`, no espera) y abrir la gota con la `Notification` "esperando" de Claude Code (el `Stop` ya avisa; sería ruido) | revisión; `npm run build` |
| 4 | **0.3.0-beta.2**: novedades es/en, QA, ADR 0018, M2, versión, `check.cmd` en el PC, y aviso a Jose para `publish.cmd` (su contraseña) | `release_checks`; `check.log` RESULT OK; `publish.log` RESULT OK |

## Decisiones

| # | Decisión | Elegido | Por qué |
|---|---|---|---|
| H-1 | Aviso que la app quita a los pocos segundos | Se queda en ASTRA hasta que el usuario lo descarta (o 3 días, o la lista llena, 50). Regla: lo que llegó mientras ASTRA miraba y Windows quita **antes de 30 s** se conserva; lo que se va más tarde (leído en la app, quitado en el centro de Windows) desaparece también | Es lo que Jose pide ("no me llegan"); 30 s separa el auto-borrado de las apps (5–20 s) de una acción del usuario. Lo que ya estaba al arrancar ASTRA nunca se conserva: no se sabe cuándo llegó |
| H-2 | Versión | 0.3.0-beta.2 | Orden de las betas (ADR 0017) |
| H-3 | Firma en GitHub Actions | Fuera (`manifest` y `TAURI_SIGNING_*`) | La clave no sale del PC de Jose (G-4); además ese manifiesto apuntaba a un sitio que ninguna copia lee |
| H-4 | `MAX_TOKENS` | 8192 | Respuestas largas (código, listas) se cortaban; todas las IAs lo admiten; solo cuesta más cuando la respuesta es larga de verdad |
| H-5 | Prueba de actualización en Windows | La hace la propia beta.1 de Jose al publicar beta.2 | Es la prueba real; no hace falta instalar una 0.0.1 |

## Siempre / Nunca

- Siempre: cada defecto con su test o su comprobación; nada que no se haya leído en el código; textos en español e inglés.
- Nunca: funciones nuevas que no pidió nadie; APIs sin comprobar; firmar fuera del PC de Jose; escribir su contraseña.

## Progreso

| Fase | Estado | Commit |
|---|---|---|
| 1 | hecho (5 tests del libro de avisos) | `b512033` |
| 2 | hecho (QA 128–155) | `b512033` |
| 3 | hecho | `b512033` |
| 4 | novedades, QA, ADR 0018, M2, versión 0.3.0-beta.2; `check.cmd` en el PC **RESULT: OK** (tests, clippy, build 149 s); publicación pendiente de Jose (`publish.cmd` + su contraseña) | `b512033` |

## Registro de ejecución

- Nube: `cargo fmt`, `clippy -D warnings` (Linux y Windows 1.99), 266 tests de Rust (261 + 5), `tsc`, 133 de vitest (131 + 2), `npm run build`. PC: `check.cmd` RESULT OK sobre `b512033`.
- La revisión por áreas se hizo con cinco revisores independientes; de sus hallazgos se descartaron dos tras leer el código (ver fase 3) y se comprobaron los demás en el código, la plantilla NSIS de Tauri 2.10.1 y el plugin de actualizaciones 2.13.1 antes de tocar nada.
- Sin prueba en vivo en Windows de la conservación de avisos (es cosa de Jose y sus amigos con Discord): el comportamiento está cubierto por tests puros del libro de avisos y el resto de la lectura no cambió. La propia beta.1 instalada de Jose hará la prueba de actualización a beta.2 (H-5).
