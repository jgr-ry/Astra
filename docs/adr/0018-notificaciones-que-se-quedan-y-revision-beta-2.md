# ADR 0018 — Ronda H: notificaciones que se quedan (Discord), revisión por áreas y 0.3.0-beta.2

- Estado: aceptada (10 oct 2026). Plan y registro: [`docs/dev/plan-ronda-h.md`](../dev/plan-ronda-h.md).
- Contexto: con la beta.1 repartida, los usuarios reportaron que "las notificaciones de Discord no llegan". Jose pidió arreglarlo, revisar todo en busca de fallos y mejorar cuanto se pudiera antes de la siguiente actualización.

## Lo que pasaba con Discord

Discord sí usa los avisos nativos de Windows (Electron → `ToastGeneric`, que ASTRA lee bien), pero **los quita del centro de notificaciones 5 s después de mostrarlos** (su `setTimeout(close, 5000)` acaba en `ToastNotificationHistory.Remove`; comprobado en el código de Electron y en una investigación pública). Muchas webs hacen lo mismo con los suyos (`notification.close()`). ASTRA enseñaba una copia de la lista de Windows leída cada 1,5 s: el aviso aparecía y a los pocos segundos ya no estaba; con "Al llegar: no abrir", ni se veía.

## Decisión: ASTRA lleva su propia lista

- Lo que **llegó mientras ASTRA miraba** y Windows pierde **antes de 30 s** fue la app quien lo quitó: se queda en ASTRA hasta que el usuario lo descarta (o 3 días, o 100 avisos). 30 s separa el auto-borrado de las apps (5–20 s) de una acción del usuario.
- Lo que se va **más tarde** (leído en la app, quitado en el centro de Windows, caducado) desaparece también de ASTRA, como antes.
- Lo que **ya estaba** al empezar a leer nunca se conserva: no se sabe cuándo llegó.
- Lo descartado en ASTRA no vuelve aunque Windows lo liste un momento más; descartar relee la lista al instante.
- La lectura acepta cualquier binding con texto (plantillas antiguas); retirar el permiso en Windows vacía la lista al momento; el logo de una app se pide hasta tres veces.
- Límites honestos (`QA.md`): ASTRA no puede saber si un aviso de Discord se leyó en Discord; un aviso quitado por su app antes de la siguiente lectura (1,5 s) no se ve; apps con avisos propios (fuera de Windows) o configuradas para no ir al centro de notificaciones no se pueden leer.

## Revisión por áreas

Cinco revisiones independientes (plataforma, app, núcleo, interfaz, relé e instalador), cada hallazgo comprobado en el código (y en la plantilla NSIS de Tauri y el código del plugin de actualizaciones) antes de tocarlo. Resultado: defectos 128–155 de `QA.md`, todos corregidos, con test donde el comportamiento se aísla. Los más serios: tras un fallo del instalador ASTRA seguía viva pero invisible (`cleanup_before_exit` oculta las ventanas); desinstalar devolvía los banners con ASTRA viva; "Iniciar con Windows" ignoraba la marca `StartupApproved` del Administrador de tareas; `pactl` traducido en Linux; ganchos de Codex y Cursor rotos con `&` en el nombre de usuario; búsqueda de archivos cuadrática.

## Fuera

- `release.yml` ya no firma ni publica manifiestos: la clave no sale del PC de Jose (ADR 0017) y ninguna copia lee otra cosa que `ASTRA-UPDATES`.
- Sin cambios de funciones: ninguna función nueva que no pidiera nadie.
