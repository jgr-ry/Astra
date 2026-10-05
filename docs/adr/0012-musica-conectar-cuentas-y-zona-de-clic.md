# ADR 0012 — Buscar en la canción, conectar cuentas sin copiar claves, zona de clic e iconos pequeños

- Estado: aceptada (6 oct 2026).
- Contexto: Jose pide poder elegir la parte de la canción con la barra; que la música se anime al cambiar de canción y al pausar (ahora la portada cambia de golpe y el ecualizador se para en seco); conectar las IAs y las cuentas (GitHub…) más fácil; poder pasar de página cuando arriba están las notificaciones; abrir la gota un poco más abajo del borde; y que el icono de la barra de tareas y la bandeja sea el nuevo.
- Decisiones de Jose: zona de clic **ajustable, 14 px por defecto**; conectar con **atajos + detectar** (sin registrar una app OAuth de GitHub).

## Buscar en la canción

- Windows: `GlobalSystemMediaTransportControlsSession.TryChangePlaybackPositionAsync` (ticks de 100 ns desde el `StartTime` de la línea de tiempo). Solo si el reproductor lo permite (`PlaybackControls.IsPlaybackPositionEnabled`) y se conoce la duración: `MediaInfo.canSeek`.
- Linux: MPRIS `SetPosition(trackid, µs)`; sin `mpris:trackid`, `Seek(offset)` relativo. `CanSeek`. ASTRA escucha también la señal `Seeked` (la posición de MPRIS cambia sin `PropertiesChanged`).
- La barra mide 18 px de alto para agarrarla bien, engorda bajo el puntero y al arrastrar; los tiempos siguen al dedo; las flechas mueven 5 s. Al soltar, la barra salta al momento y un informe viejo del reproductor (Windows actualiza la línea de tiempo tarde) no la devuelve atrás durante 3 s (`keepSeek`). Saltos (canción nueva, búsqueda) sin la transición de 1 s.

## Animaciones de la música

- Portada nueva: entra encima de la anterior (opacidad, escala 1,14 → 1, desenfoque) mientras la vieja se va; título y artista entran deslizándose. No al abrir el panel, solo al cambiar.
- Ecualizador (panel y notch): cada barra ondula dentro de un contenedor que marca su tamaño. Al pausar, la onda se congela donde está y el contenedor baja suave (700 ms); al reanudar, sigue desde ahí. Todo con `transform` (compositor), parado con el panel cerrado.

## Pasar de página con la rueda

- Una lista que se desplaza (notificaciones, chat) se queda la rueda hasta su final; un gesto que **empieza** en el final pasa de página (`panel/wheel.ts`); un gesto lateral siempre pasa. Antes la lista se la quedaba siempre aunque solo sobraran 4 px: dos notificaciones de dos líneas medían más de lo calculado (74 px por tarjeta, no 64) y la rueda nunca cambiaba de página.
- Los puntos de página tienen un área de clic de 13 px (el punto sigue siendo de 5).

## Zona de clic de la gota

- `general.grabDepth` (Ajustes › Gota › Zona de clic): Fina 6, Normal 14 (por defecto), Amplia 22 px; de 4 a 24 si se edita a mano. Rust (click-through) y la página (presencia) usan el mismo valor; sustituye a `grabDepth` de los tokens de física (ADR 0008).
- Más abajo de la zona, el clic sigue llegando a la ventana de debajo (pestañas, barra de título); los botones de una ventana maximizada siguen libres.

## Conectar cuentas

- Lo puro en `astra-core/src/connect.rs` (páginas, prefijos de clave, máscara, variables de entorno, PKCE de OpenRouter); lo que toca el sistema en `astra-app/src/connect.rs`. **Una clave nunca llega a la página**: Rust la lee, la comprueba, la guarda en el almacén de credenciales y devuelve una pista (`sk-ant-…a1b2`). Nada se usa sin un clic.
- **Crear clave**: abre la página oficial (tabla fija en Rust, no URLs de la página). GitHub: plantilla de token *fine-grained* de solo lectura (`pull_requests`, `checks`, `statuses`, 90 días); el usuario elige los repositorios.
- **Clave copiada** (Windows): tras "Crear clave", al volver a Ajustes se mira el portapapeles; si hay una clave con el prefijo de esa cuenta (`sk-ant-`, `sk-or-`, `AIza…`, `github_pat_`, `rk_live_`…) se ofrece con su pista y se guarda con un clic. "Pegar la copiada" hace lo mismo a la vez. Lo marcado como privado por un gestor de contraseñas no se lee. En Linux, pegar en el campo.
- **En este PC**: claves en variables de entorno conocidas (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`/`GOOGLE_API_KEY`, `OPENROUTER_API_KEY`, `GITHUB_TOKEN`/`GH_TOKEN`, `VERCEL_TOKEN`, `STRIPE_API_KEY`, `RESEND_API_KEY`, `NOTION_TOKEN`/`NOTION_API_KEY`, `CAL_API_KEY`, `N8N_API_KEY`), la GitHub CLI (`gh auth token`, sin ventana) y Ollama / LM Studio abiertos. Se enseñan con "Usar".
- **OpenRouter**: OAuth PKCE documentado (sin registrar app). Verificador de 48 bytes aleatorios, reto S256, `state` contra CSRF; escucha solo en el loopback (127.0.0.1 y ::1) en un puerto del sistema, `callback_url=http://localhost:<puerto>/callback`, 5 min como mucho, "Cancelar" lo cierra. La pestaña del navegador espera al canje (`POST /api/v1/auth/keys`) y dice lo que pasó de verdad.
- Claude, OpenAI y Gemini no ofrecen un inicio de sesión que una app de escritorio pueda usar para sacar una clave de API: atajo + clave copiada. El login de GitHub por *device flow* exigiría registrar una OAuth App: descartado por ahora.

## Iconos pequeños

- Logo más luminoso (cielo índigo, misma estrella en órbita) y una versión para 16–48 px sin brillo ni estrellitas, con la estrella y la órbita más gruesas. `icon.ico` lleva 16, 20, 24, 32, 40, 48 (versión pequeña), 64, 128 y 256. Antes, el cuadrado azul noche se perdía en una barra de tareas oscura y solo se veía un punto.
- La bandeja tiene su propia imagen (`icons/tray.png`, 32 px) en vez de reducir la del exe.
- `build.rs` vuelve a ejecutarse si cambian los iconos: el icono del exe se incrusta ahí y antes solo se rehacía al cambiar la configuración.
