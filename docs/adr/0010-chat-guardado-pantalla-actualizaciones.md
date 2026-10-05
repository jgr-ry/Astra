# ADR 0010 — Chat guardado, archivos, mirar la pantalla y actualizaciones

- Estado: aceptada (2026-10-05).
- Contexto: se pide que el chat no se borre al salir de la gota o de ASTRA (solo al terminarlo o tras X minutos sin uso, a elegir), adjuntar archivos desde el chat, que la IA pueda "mirar la pantalla", un apartado de actualizaciones con un sistema para actualizar sin ir al repositorio, elegir qué sale en el panel y en el notch y en qué orden, y una pequeña separación entre la gota y el borde superior.

## Chat guardado

- La conversación vive en Rust (`crates/astra-app/src/chat.rs`) y se guarda en `state/chat.json` (carpeta de ASTRA del usuario; en Linux 0700): lo que se ve (`Transcript`: textos, quién respondió, avisos, nombres de archivos, nunca rutas) y lo que se manda a la IA (`Conversation`). Se escribe al terminar cada respuesta (no en cada trozo), siempre el último estado, de forma atómica.
- Se borra (memoria y disco) al pulsar **Nueva conversación** o cuando pasan los minutos elegidos sin pregunta ni respuesta (Ajustes › IA › *Borrar el chat tras*: 5, 15, **30** —por defecto—, 60 min, 4 h, 1 día o nunca). El reloj mira la hora real al menos una vez por minuto, así el tiempo con el PC dormido cuenta. Un archivo caducado se borra al arrancar.
- Recargar la gota, cerrarla, apagar la función Chat (para la respuesta en curso, nada más) o salir de ASTRA ya no la borran. La gota pide `chat_history` al cargar y, si una respuesta seguía escribiéndose, sigue con ella.
- Solo se guarda lo que todavía se puede enviar: los últimos 16 mensajes y, de los adjuntos, los más recientes que caben en una petición (24 MB codificados; la API admite 32 MB). Los anteriores se sustituyen por una nota. Así el archivo no crece sin límite.
- No es un secreto (como el historial de un navegador): no va cifrado, pero no sale del PC, no entra en las copias de seguridad y se borra entero al terminar la conversación.

## Archivos

- Botón de clip (diálogo Abrir del sistema, `tauri-plugin-dialog`, desde Rust) y soltar en la gota: hasta 5 por pregunta, 20 MB juntos, en cualquier turno (antes: uno, solo en el primero). Soltar ya no empieza otra conversación.
- La lista blanca sigue: Rust solo lee rutas que el usuario dio (soltadas, elegidas o capturas propias). Un problema con un archivo devuelve la pregunta y los archivos al campo.

## Mirar la pantalla

- Botón en el chat. Solo captura cuando se pulsa, el monitor de la gota, sin ASTRA, y la imagen se ve en el campo antes de enviarla; se puede quitar (se borra). Al enviarla se borra el PNG (va dentro de la conversación). Las capturas pendientes se borran al arrancar y al terminar la conversación.
- Windows: copia GDI de la pantalla (`BitBlt` + `CAPTUREBLT`) con la ventana de la gota en `WDA_EXCLUDEFROMCAPTURE` durante la copia (Windows 10 2004+, documentado por Microsoft; dos `DwmFlush` para que DWM componga sin ella). En compilaciones anteriores esa marca pinta la ventana en negro, así que allí la página se oculta un instante.
- Linux X11: `GetImage` de la ventana raíz con una conexión propia; no hay forma de excluir una ventana, así que la página se oculta un instante. Wayland: no se ofrece (solo con el portal, que pregunta cada vez).
- Se reduce a 1568 px en el lado largo (lo que recomienda Anthropic; más grande la API la reduce igualmente) promediando áreas, y se guarda en PNG. Otros proveedores la reciben como `image_url`; los locales sin visión responden con su error.

## Actualizaciones

- `tauri-plugin-updater` desde Rust (`crates/astra-app/src/updates.rs`), sin permisos para las páginas. TLS del sistema como el resto (sin rustls/ring) y sin soporte zip (los paquetes v2 son el instalador y la AppImage).
- Cada paquete va firmado con minisign; el plugin no instala nada cuya firma no coincida con la clave pública. La clave privada se crea **en el PC del usuario** (`tools/release/new-update-key.cmd`), nunca en otro sitio; subirla como secreto de GitHub para que Actions firme es decisión suya.
- `crates/astra-app/updater.json` (clave pública + dirección `https://` de `latest.json`) se lee al compilar. Vacío = esta compilación no tiene servidor: Ajustes lo dice y ASTRA no se conecta a nada.
- Windows: el instalador NSIS en modo pasivo; ASTRA se despide antes (devuelve los banners de Windows, vacía el log) porque el plugin sale con `exit(0)`. Linux: solo la AppImage se actualiza sola; `.deb`/`.rpm`, con su paquete.
- Buscar al iniciar (Ajustes › Actualizaciones, activado): 45 s después de arrancar, y si hay versión nueva lo avisa la gota con un botón a Ajustes.
- `release.yml`: con el secreto, firma (`bundle/updater.json` → `createUpdaterArtifacts`) y sube `latest.json` a la *release* en borrador (`tools/release/manifest.py`). Sin el secreto, todo como antes.
- Pendiente de decidir: el repositorio es privado y las descargas de una *release* privada no son públicas. Opciones: hacerlo público, publicar las *releases* en un repositorio público aparte, u otro servidor `https://`. `requireSignedVersion` (protege de que un servidor comprometido sirva una versión antigua firmada como nueva) queda apagado: la CLI de Tauri 2.12 aún no escribe la versión en la firma (comprobado con una clave de prueba desechable); activarlo cuando lo haga.

## Panel, notch y gota

- `general.pages` y `general.notchItems`: listas ordenadas de `{id, visible}` que se completan con lo nuevo; Ajustes › Gota permite ocultar y reordenar. El reloj es un elemento del notch (apagado por defecto). Una petición de permiso o una pregunta de un agente pasan siempre delante.
- `general.dropGap` (0–8 px, 3 por defecto): solo la gota flota un poco por debajo del borde; el notch sigue pegado.
