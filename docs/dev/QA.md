# QA — revisión integral (octubre de 2026)

Revisión de todo el código (núcleo, app, plataforma Windows/Linux, relé de agentes y UI), pruebas automáticas nuevas y pruebas en vivo en Windows 11 y Linux. Cada defecto encontrado está corregido, con su causa, el arreglo y la prueba que lo cubre.

## Cómo se hizo

1. **Lectura completa por áreas** (cuatro revisiones independientes: `astra-core`, `astra-app`, `astra-platform` + `astra-hook`, `ui/`). Cada hallazgo se comprobó leyendo el código de alrededor antes de tocarlo; los que no se sostenían se descartaron.
2. **Un test por defecto** siempre que el comportamiento se puede aislar (función pura, proceso real o servidor simulado). Lo que depende de Windows o de un escritorio real se probó en vivo (sección final).
3. **Verificación**: `cargo fmt`, `cargo clippy -D warnings` (Linux y destino Windows), `cargo test --workspace`, `tsc --noEmit`, `vitest`.

## Ejecutar las pruebas

```bash
cargo test --workspace                 # Rust: 255 tests (núcleo, plataforma, app, relé como proceso real)
npm test                               # UI: 131 tests (vitest)
npx tsc --noEmit                       # tipos de la UI
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --target x86_64-pc-windows-msvc --workspace --all-targets -- -D warnings   # desde Linux, con el target instalado
```

En Windows, `tools/dev/check.cmd` hace todo lo anterior y un build de release (resultado en `.astra-dev\check.log`).

Respecto a la versión anterior (`e9e2c79`): +35 tests de Rust y +21 de UI. Los nuevos cubren, además de cada defecto, el relé ejecutado como proceso real contra un ASTRA simulado (`crates/astra-hook/tests/relay.rs`), el store del chat contra un puente simulado, las acciones de la paleta, las filas de pasos de agente, el dueño del teclado y los textos de las integraciones.

## Defectos encontrados y corregidos

Severidad: **Alta** = pérdida de datos o de la función; **Media** = funciona mal en un caso realista o es un riesgo de seguridad/privacidad; **Baja** = caso límite.

| # | Área | Severidad | Problema (causa) | Solución | Prueba |
|---|---|---|---|---|---|
| 1 | Hooks de agentes | Alta | Al instalar o quitar, `entry_is_ours` buscaba la subcadena `astra-hook` y borraba el grupo entero: se perdían hooks del usuario del mismo grupo o scripts suyos con ese texto en la ruta. | Solo es nuestro un comando cuyo programa se llama `astra-hook(.exe)`; se quitan nuestros hooks dentro del grupo y el grupo solo si queda vacío. | `only_the_relay_itself_counts_as_ours`, `a_users_hook_in_the_same_group_as_ours_survives` |
| 2 | Hooks de agentes | Baja | Quitar los hooks reordenaba las claves del usuario (`Map::remove` = `swap_remove` con `preserve_order`). | `shift_remove`. | `removing_keeps_the_users_key_order` |
| 3 | Hooks de agentes | Media | Escribir `settings.json` sustituía un enlace simbólico (dotfiles) por un archivo y perdía los permisos (0600 → 0644); el archivo se leía dos veces (huella y contenido podían diferir). | Se escribe el destino real del enlace, se copian los permisos al temporal y se lee una sola vez. | `writing_keeps_a_symlink_a_symlink_and_the_files_permissions` |
| 4 | Hooks de agentes | Baja | La vista previa (LCS) no tenía tope: un `settings.json` de miles de líneas podía pedir cientos de MB. | Recorte de prefijo/sufijo comunes y tope de celdas. | `a_long_file_with_a_small_change_diffs_quickly_and_correctly` |
| 5 | Ajustes (archivos) | Alta | Un archivo de una versión más nueva con un valor desconocido (p. ej. una IA nueva) no se podía leer: se apartaba como `.corrupt` y se escribían valores por defecto, y al volver a una versión anterior se perdía la configuración. | Un archivo del futuro nunca se aparta ni se sobrescribe (solo lectura y valores por defecto en esa sesión); la lista de IAs ignora las desconocidas. | `a_newer_file_this_version_cannot_parse_is_left_alone`, `unknown_ais_are_skipped_and_v1_is_not_doubled` |
| 6 | Ajustes (archivos) | Media | Un archivo existente pero ilegible (bloqueado por un antivirus u OneDrive) se podía sobrescribir con valores por defecto al cambiar un ajuste; el aviso decía "guardado como " con el nombre vacío. | Ese dominio queda en solo lectura en esa sesión, con un aviso propio. | `a_file_that_cannot_be_read_must_not_be_saved_over` |
| 7 | Arranque | Alta | La lectura previa de `general.json` (idioma) y de `developer.json` (nivel de log) usaba `load`, que aparta un archivo roto: la carga real lo veía "nuevo", escribía valores por defecto sin aviso y en el siguiente guardado pisaba el `.bak` bueno. | `config::peek` (lee el archivo o su copia sin tocar nada) para esas lecturas; la carga real recupera y avisa. | revisado en código; `peek` sin efectos |
| 8 | Ajustes (archivos) | Baja | `schemaVersion` mayor que u32 se truncaba (2³²+1 → 1) y se "migraba"; un guardado fallido dejaba el temporal en disco. | Fuera de rango = del futuro; el temporal se borra si falla. | `a_newer_file_this_version_cannot_parse_is_left_alone` |
| 9 | Chat IA | Media | Errores de Claude mal clasificados: 404 (modelo retirado), 504 y otros 5xx o 413 daban "api" y no pasaban a la siguiente IA; un error a mitad de stream perdía su tipo; la clave errónea de Gemini (400) tampoco cambiaba de IA. | Clasificación por `error.type` y luego por estado (404 → modelo, 5xx → sobrecarga, 413 → demasiado largo); los errores del stream llevan su código; 400 `API_KEY_INVALID` → sin autorización. | `errors_are_classified_by_their_type_then_their_status`, `gemini_wrong_key_falls_back_and_stream_errors_carry_their_kind` |
| 10 | Chat IA | Media | Una URL local con `/v1` (como la muestra LM Studio) acababa en `/v1/v1/chat/completions` → 404. | El `/v1` final se quita al guardar. | `unknown_ais_are_skipped_and_v1_is_not_doubled` |
| 11 | Chat IA | Baja | Un stream que terminaba sin línea en blanco final (o sin `[DONE]`, típico de servidores locales) perdía el último trozo; una respuesta cortada por longitud parecía completa; el búfer podía crecer sin límite. | `finish()` al cerrar, aviso "respuesta cortada", tope de 4 MB por trama. | `a_last_frame_without_its_blank_line_still_counts_and_cut_replies_are_known`, `cut_and_unterminated_streams_end_properly`, `a_runaway_frame_is_dropped_not_kept` |
| 12 | Chat IA | Baja | Imágenes de hasta 20 MB se enviaban a Claude, cuyo límite es 5 MB por imagen (error 400 genérico). | Límite de 5 MB para imágenes (PDF sigue en 20 MB). | código |
| 13 | Chat IA | Baja | Dos envíos rápidos seguidos (mientras se codifica un PDF) creaban dos preguntas y dos respuestas a la vez, y un fallo en una borraba la pregunta de la otra. | Los envíos se serializan con un mutex asíncrono. | código |
| 14 | Chat IA | Baja | La clave se leía del almacén de secretos dentro de una tarea async (bloqueaba un worker si el llavero estaba bloqueado). | `spawn_blocking`. | código |
| 15 | Chat (UI) | Media-baja | Pulsar Intro mientras llegaba una respuesta borraba la pregunta escrita sin enviarla; lo mismo con una pregunta desde la paleta. | La pregunta se queda en el campo del chat mientras hay una respuesta en curso. | `chat.test.ts` |
| 16 | Agentes | Media | Durante una pregunta o un permiso, el `PreToolUse` genérico (que llega junto al de la pregunta) o herramientas en paralelo bajaban la sesión a "trabajando": la tarjeta seguía esperando pero el notch y el orden ya no lo reflejaban. | El estado no baja mientras la sesión tenga una pregunta o un permiso pendiente. | `tool_events_around_a_question_keep_it_asking` |
| 17 | Agentes / automatizaciones | Media | Si el reloj retrocedía (sincronización, zona horaria), un permiso no caducaba hasta que el reloj lo alcanzaba (y las peticiones nuevas volvían a la terminal); las reglas quedaban bloqueadas por el "descanso" ese tiempo. | Los instantes "en el futuro" pasan a ser ahora; el descanso solo cuenta tiempos pasados. | `a_clock_that_goes_back_does_not_freeze_timeouts` |
| 18 | Registros (privacidad) | Media | El filtro de secretos de los logs no reconocía claves de OpenAI (`sk-proj-`, `sk-`), OpenRouter, Gemini (`AIza…`) ni tokens `ghs_`/`ghu_`/`ghr_`; `Bearer` solo en mayúscula exacta. | Prefijos añadidos con longitud mínima; esquemas sin distinguir mayúsculas y con longitud de credencial. | `every_kind_of_key_astra_stores_is_masked`, `ordinary_text_is_untouched` |
| 19 | Integraciones (Stripe) | Media | Con saldo en varias monedas se sumaban (1000 EUR + 5000 USD = "6000 EUR"). | Se suma por moneda y se muestra la de mayor saldo. | `stripe_never_adds_different_currencies` |
| 20 | Diffs en vivo | Baja | Los borrados de Codex (`*** Delete File:`) no aparecían y los renombrados (`*** Move to:`) salían con el nombre viejo; una edición grande con un cambio pequeño contaba como "todo borrado, todo añadido". | Cambio "archivo borrado", nombre nuevo tras mover, prefijo/sufijo comunes fuera del LCS. | `codex_deletes_and_moves_are_changes_too`, `a_big_edit_with_a_small_change_counts_only_the_change` |
| 21 | Copias de seguridad | Baja | Una copia podía incluir un archivo que luego no pasaba la comprobación (sin `schemaVersion`), y entonces se rechazaba entera al restaurar. | Al crearla se aplica la misma comprobación que al restaurar. | `a_part_that_would_fail_its_check_is_left_out_not_poisoning_the_backup` |
| 22 | Agentes (relé) | Media | Apagar y encender Claude Code mientras trabajaba dejaba los hooks muertos hasta reiniciar: las conexiones abiertas no se cerraban, el nuevo servidor no podía crear la pipe (`first_pipe_instance`) y quedaba una tarea terminada que `set_enabled(true)` daba por viva. | Conexiones registradas y abortadas al apagar; tarea terminada = ninguna; creación reintentada 15 × 200 ms (pipe de Windows y socket de Linux). | código + prueba en vivo |
| 23 | Ajustes / plataforma | Media (Linux) | Lecturas bloqueantes del llavero (Secret Service) y de D-Bus en el hilo principal (`settings_get`, `surface_boot`, `ai_key_present`, guardar claves, abrir n8n) y en workers de tokio (integraciones, lista de modelos): con el llavero bloqueado la UI se congelaba; power-profiles-daemon se consultaba cada segundo desde la vista Sistema. | Comandos `#[tauri::command(async)]`; presencia de claves en caché, precalentada al arrancar; lecturas en `spawn_blocking`; power-profiles-daemon solo desde el hilo de energía (cada 30 s) y la UI lee el último valor. | código + prueba en vivo |
| 24 | Ajustes | Baja | La caché de claves calculada fuera del lock pisaba un `keys_changed()` simultáneo: Ajustes mostraba "sin clave" para una clave recién guardada. | Contador de generación: una lectura vieja no se guarda. | código |
| 25 | Seguridad (ventanas) | Media | La gota tenía permiso para reescribir cualquier dominio de ajustes (URL de Ollama/LM Studio, funciones, desarrollador…); además escribía una copia del resto que podía estar desfasada. | Desde la gota solo `general.doNotDisturb` y `ai.active`, aplicados campo a campo sobre lo actual; cualquier otro dominio se rechaza. | código + prueba en vivo |
| 26 | Ajustes | Baja | Carrera al guardar (Ajustes frente a bandeja o automatización): el disco y la memoria podían divergir y un cambio se perdía al reiniciar. | Guardar y sustituir bajo el lock del dominio, en todos los dominios. | código |
| 27 | Integraciones (GitHub) | Media | Una búsqueda fallida (límite secundario, 403) vaciaba PRs y revisiones: en el sondeo siguiente todas las revisiones parecían nuevas (aviso falso y la gota se abría); un fallo al leer los checks perdía el aviso "CI terminado". | Lo que no se pudo leer conserva el valor anterior (`github_carry_over`). | `a_failed_github_request_is_never_news` |
| 28 | Copias de seguridad | Baja | La copia automática previa a restaurar podaba por fecha todas las copias: restaurar la más antigua la borraba y las restauraciones repetidas eliminaban copias manuales; entre restaurar y reiniciar, un guardado (automatización, bandeja) podía pisar lo restaurado. | Copias automáticas y manuales se podan por separado y la que se restaura nunca se borra; todos los dominios en solo lectura hasta el reinicio. | `automatic_copies_never_push_out_the_users_backups_or_the_one_restored` |
| 29 | Notificaciones (Windows) | Baja | `banners.json` se leía, modificaba y escribía desde dos hilos sin lock: se perdía una entrada y esa app se quedaba sin banners de Windows para siempre; al salir, una lectura en curso podía volver a ocultarlos. | Un mutex; al salir se para el lector antes de restaurar. | código |
| 30 | Relé (seguridad) | Media | La pipe se abría sin `SECURITY_SQOS_PRESENT`: un servidor que ocupara el nombre (una cuenta con `SeImpersonatePrivilege`, con ASTRA cerrado) podía suplantar al usuario antes de la comprobación del SID. | `SECURITY_IDENTIFICATION`: el servidor puede saber quién es el cliente, nunca actuar como él. | código (clippy Windows) |
| 31 | Agentes ("Abrir terminal") | Media | Casi nunca funcionaba: se guardaba el PID del shell efímero que lanzó el hook, que ya no existe cuando el usuario pulsa; y un PID reciclado podía traer al frente una ventana ajena. | El relé envía la cadena de ancestros con su hora de inicio en el momento del evento; ASTRA solo usa los procesos que siguen siendo los mismos (misma hora de inicio). | `the_terminal_is_found_through_ancestors_recorded_with_their_start_times` + prueba en vivo |
| 32 | Música / notificaciones (Windows) | Media | `.join()` sin plazo en WinRT: un reproductor colgado (navegador congelado) bloqueaba para siempre el hilo de medios (sin actualizaciones y sin poder pararlo). | `join_within`: espera con plazo (2 s reproductor, 5 s Windows) y cancela la operación. | código (clippy Windows) |
| 33 | Música (Linux) | Baja-media | Panic al decodificar una URL de carátula con `%` seguido de un carácter multibyte (`50%aé.jpg`): el hilo de medios moría. `%+1` además se decodificaba como 0x01. | Decodificación sobre bytes con dígitos hexadecimales. | `odd_escapes_never_panic_and_are_kept_as_written` |
| 34 | Relé | Baja | Leía stdin sin plazo ni tope (un agente que no cerrara stdin colgaba el relé); con stdin vacío o JSON inválido, Cursor no recibía `{"continue":true}` y bloqueaba el prompt. | Lectura con plazo de 2 s y tope de 8 MiB; Cursor recibe "continue" si el evento no se pudo leer; la respuesta de ASTRA tiene tope de 64 KiB. | `tests/relay.rs` (relé real: sin ASTRA, ASTRA simulado, stdin abierto) |
| 35 | Linux X11 | Baja | La reconexión a X11 era código muerto y un panic con el lock tomado lo envenenaba: sin puntero global hasta reiniciar. | Se detecta la conexión rota y se reconecta con 5 s de espera; el lock tolera el envenenamiento. | código + prueba en vivo |
| 36 | Windows (llavero) | Baja | Una credencial vacía tiene el blob nulo: `from_raw_parts(null, 0)` es comportamiento indefinido. | Se comprueba antes. | código |
| 37 | Windows (portapapeles) | Baja | `write_clipboard` perdía la memoria global si `GlobalLock` o `SetClipboardData` fallaban. | `GlobalFree` en esos casos. | código |
| 38 | Monitor del sistema | Baja | "Cargando" con el portátil enchufado al 100 % (se usaba `ACLineStatus`). | El mismo criterio que el módulo de energía (`BatteryFlag & 8`). | código |
| 39 | Música (Linux) | Baja | Con dos reproductores sonando el panel saltaba de uno a otro (el orden de D-Bus no está garantizado). | Se mantiene el que se muestra mientras siga sonando; elección determinista. | `the_player_shown_stays_while_it_still_plays` |
| 40 | Inicio con la sesión (Linux) | Baja | `Exec=` sin escapar (`"`, `$`, `` ` ``, `\`, `%`, saltos de línea: se podían inyectar claves en el `.desktop`) y `X-GNOME-Autostart-enabled=false` no contaba como apagado. | Solo una ruta limpia entre comillas (otra se rechaza con error) y el interruptor de GNOME se respeta. | `only_a_plain_quoted_path_goes_into_exec`, `an_entry_switched_off_by_the_desktop_counts_as_off` |
| 41 | Windows | Baja | `TOKEN_USER` se leía de un `Vec<u8>` (alineación 1). | `Vec<u64>`. | código |
| 42 | UI (gota) | Alta | Una notificación, una integración o una nota con el panel abierto cambiaban la vista: la paleta o el chat se desmontaban, el texto se perdía y el teclado volvía a la app anterior (lo que se seguía tecleando acababa en otra ventana). | Con el panel abierto la vista queda pendiente para la próxima apertura; el borrador del chat vive en el store. | código + prueba en vivo |
| 43 | UI (teclado) | Alta | Carrera por el foco entre vistas: la que salía devolvía el teclado 170 ms después de que la nueva lo tomara y el campo nuevo se quedaba sordo. | Un único dueño del teclado (`claim`/`release`); soltar solo si aún se es el dueño. | `keyboard.test.ts` |
| 44 | UI (agentes) | Media | El botón "+N −M" de un paso nunca aparecía: la fila en caché no recibía el `change` que Rust añade después al mismo paso. | Filas con su paso en una señal. | `agentRows.test.ts` |
| 45 | UI (privacidad) | Media | Un archivo arrastrado y abandonado se enviaba horas después con una pregunta de la paleta, sin mostrarlo. | Se descarta al ocultarse la gota si no hay conversación; la paleta nunca adjunta archivos. | `chat.test.ts` |
| 46 | UI (preguntas) | Media | La tarjeta de preguntas no devolvía el teclado tras escribir "Otra respuesta" (Intro, Escape o Atrás): ASTRA seguía en primer plano y robaba el foco al editor. | El teclado se gestiona aparte del modo escritura y se suelta al salir del campo. | código |
| 47 | UI (gota) | Baja | Con "Seguir al sistema" apagado, la gota seguía usando la animación reducida de Windows. | Solo el valor ya resuelto de Ajustes. | código |
| 48 | UI (permisos) | Baja | La decisión no iba ligada a la solicitud mostrada: una "y" repetida durante la salida de la tarjeta podía aprobar una solicitud recién llegada y no vista. | Se decide el `requestId` mostrado; una tarjeta respondida no acepta más; una solicitud nueva exige un nuevo clic para usar el teclado. | `answering a request` (`agents.test.ts`) |
| 49 | UI (i18n) | Baja | `Catalog.ago` lanzaba `RangeError` con una fecha mal formada (p. ej. Notion) y tumbaba la vista. | Texto vacío. | `relative times: each boundary, the future, and a malformed date` |
| 50 | UI (gota) | Baja | Al terminar una espera fijada (un permiso respondido en la terminal) el panel se cerraba de golpe, porque contaba el tiempo desde que el puntero se fue; `reveal` con el panel abierto lo degradaba. | El tiempo vuelve a empezar; `reveal` no toca un panel abierto. | `presence.test.ts` (2 nuevos) |
| 51 | Chat IA | Baja | Un byte no UTF-8 en el stream detenía la decodificación: todo lo que llegaba después quedaba retenido. | `take_utf8`: sustituye lo inválido y solo espera un carácter cortado al final. | `bytes_become_text_across_chunks_and_bad_bytes_do_not_stall_it` |
| 52 | Agentes ("Abrir terminal") | Media | **Encontrado en vivo (Windows).** Con una consola clásica la ventana pertenece a `conhost.exe` (hijo del shell, no antecesor), así que la búsqueda subía hasta `explorer.exe` y traía al frente una ventana del Explorador de archivos. | El relé anota la ventana de la consola que comparte con el agente (la consola clásica, o la ventana de Windows Terminal dueña de la pseudoconsola) con su proceso y su hora de inicio; ASTRA la trae al frente si sigue siendo esa ventana. Si no, busca en los procesos de la sesión y sus hosts de consola, y nunca pasa del shell del escritorio. Si no encuentra nada, no trae nada. | `the_terminal_is_looked_for_in_the_session_and_its_console_never_in_the_desktop`, `the_terminal_is_found_through_ancestors_recorded_with_their_start_times` + prueba en vivo |
| 53 | Chat IA | Baja | **Encontrado en vivo.** Con LM Studio elegido sin modelo, el respaldo pasaba a Claude sin clave: el error útil ("sin modelo elegido") se cambiaba por "falta la clave" y la línea decía "respondió Claude" aunque había fallado. | El respaldo salta las IAs en la nube sin clave (la elegida sí se intenta, para decir qué falta) y, si la última también falla, dice "tampoco" / "lo intentó". | `ai_providers_are_complete_ordered_and_fall_back` + prueba en vivo |
| 54 | Paleta | Baja | **Encontrado en vivo.** Buscar "ajustes" abría Ajustes › Integraciones: la etiqueta "Ajustes de integraciones" empezaba por la palabra buscada y ganaba a "Abrir Ajustes". | Etiqueta "Abrir Ajustes de integraciones". | `typing the word for Settings finds Settings first, in each language` |
| 55 | Chat (UI) | Baja | **Encontrado en vivo.** Escribiendo la primera pregunta con el ratón lejos, el panel se cerraba a los 5 s (solo se mantenía con mensajes); abierto con "Nueva conversación" desde la paleta, el campo no tenía el teclado. | El panel se mantiene mientras hay borrador; desde la paleta el campo toma el teclado. | código + prueba en vivo |
| 56 | Chat (UI) | Baja | **Encontrado en vivo.** El registro mostraba `ResizeObserver loop completed with undelivered notifications` al crecer la conversación (el panel se redimensionaba dentro del propio aviso del observador). | La medida se aplica en el siguiente fotograma. | registro limpio en vivo |
| 57 | Ajustes › IA | Alta | **Encontrado en vivo (ronda de ADR 0010).** La página IA no se abría: la lista de "Borrar el chat tras" pasaba `catalog().t` sin su objeto (`this` indefinido) y la página fallaba al dibujarse. | Se pasa una función que llama a `catalog().t`. | prueba en vivo |
| 58 | Ajustes (Linux) | Media | **Encontrado en vivo.** Con compositor, la ventana de Ajustes era transparente en Linux (Mica solo existe en Windows): se veía el escritorio detrás de la barra lateral. | Fuera de Windows la ventana es opaca y la página pinta su fondo (`data-os`). | prueba en vivo |
| 59 | Ajustes (abrir en una página) | Baja | La lista de páginas que la gota puede abrir no tenía "Funciones" (ni la nueva "Actualizaciones"): el botón "Ver" del aviso abría General. | Añadidas, y una prueba compara la lista de Rust con la de la UI. | `every page can be opened from the drop` |
| 60 | Chat (UI) | Baja | **Encontrado en vivo.** Con archivos o una captura en el campo, el panel no crecía y la conversación quedaba aplastada bajo los botones de página. | El alto cuenta la cabecera entera (campo, archivos, avisos, lista de IAs). | prueba en vivo |
| 61 | Gota | Baja | **Encontrado en vivo.** Con la separación del borde, la gota conservaba las "orejas" del menisco y parecía un matraz. | Separada del borde no tiene orejas y su parte de arriba es redonda (gota o panel flotante). | `floating below the edge … has no ears and a rounded top` |
| 62 | Actualizaciones | Baja | **Encontrado en vivo.** Un binario sin empaquetar solo busca `linux-x86_64` en `latest.json`; la AppImage empaquetada busca antes `linux-x86_64-appimage`. | `latest.json` ofrece la clave con el tipo de paquete (los .deb/.rpm no la toman); documentado. | prueba en vivo con servidor local |
| 63 | Paleta y textos | Baja | **Encontrado en vivo (Windows).** Con LM Studio como IA del chat, la paleta decía "Nueva conversación con Claude" y "Preguntar a Claude"; Privacidad decía que el chat solo va a Anthropic. | Textos neutros ("la IA") y Privacidad describe las IAs, las capturas y la conversación guardada. | prueba en vivo |
| 64 | Chat (UI) | Baja | **Encontrado en vivo (Windows).** Elegir un archivo en el diálogo Abrir contaba como un clic fuera de la gota y la cerraba. | Mientras el diálogo está abierto, el chat queda fijado (como un permiso). | prueba en vivo |
| 65 | Gota | Alta | **Señalado por Jose.** Al revés: cuanto más se acercaba el puntero al borde, más grande se hacía la gota; entre "cerca" y "encima" `e` saltaba de 0,8 a 1 y la gota temblaba. | Cae hacia el puntero (más larga a media zona) y se recoge en una gotita al llegar al borde; encima solo se hincha un poco; muelle `fall` más suave mientras sigue al puntero (ADR 0011). | `emergence: … falls towards a pointer coming up and draws back up at the edge` + prueba en vivo |
| 66 | Gota (fluidez) | Media | El primer fotograma tras una pausa avanzaba 0 (tirón al empezar); `surface_set_shape` corría en el hilo principal; el puntero llegaba a la página a cada sondeo (8 ms). | El primer fotograma avanza uno; comando `async`; puntero como mucho cada 15 ms, siempre la última posición. | código + prueba en vivo |
| 67 | Gota y Ajustes | Media | **Señalado por Jose.** Clic derecho sacaba el menú del navegador ("Guardar como", "Imprimir", "Atrás"…) y funcionaban atajos del navegador (Ctrl+P, F5, zoom con Ctrl). | Sin menú ni atajos del navegador; los campos de texto y el texto seleccionado conservan copiar y pegar. | `an app window, not a web page` (2) + prueba en vivo |
| 68 | Ajustes (modo claro) | Media | **Señalado por Jose.** Con "Claro" sobre un Windows oscuro, Mica y la barra de título seguían oscuras y la página se veía turbia. | La ventana toma el tema elegido (`set_theme`) al abrirse y al cambiarlo. | prueba en vivo |
| 69 | Ajustes (desplegables) | Media | **Señalado por Jose (captura).** La lista de opciones de los desplegables era blanca con texto blanco: ilegible. | Las opciones llevan fondo y color del tema. | prueba en vivo (oscuro y claro) |
| 70 | Ajustes (organización) | Baja | **Señalado por Jose.** No molestar y pantalla completa en General y en Avisos; el modo juego en Sistema; Multimedia y Portapapeles solo repetían el interruptor de Funciones; Movimiento, una página de dos opciones; Plugins "próximamente"; iconos de la barra lateral con colores repetidos y la Gota negra sobre negro. | Cada ajuste en un sitio, secciones en la barra lateral, Batería solo en portátiles, enlaces antiguos redirigidos, iconos recoloreados (ADR 0011). | `every page can be opened from the drop` + capturas de todas las páginas en claro y oscuro |
| 71 | Panel (notificaciones) | Media | **Señalado por Jose.** Con las notificaciones arriba no se podía pasar de página con la rueda: dos avisos de dos líneas medían más de lo calculado (74 px por tarjeta, no 64), la lista se desplazaba 4 px y se quedaba la rueda para siempre. | Altura bien medida, y una lista que se desplaza cede la rueda en su final a un gesto nuevo (`panel/wheel.ts`); los puntos de página tienen más área de clic. | `paging with the wheel over a list` (4) |
| 72 | Música | Baja | **Señalado por Jose.** Al cambiar de canción la portada saltaba de golpe; al pausar, el ecualizador se paraba en seco (quitar una animación CSS no se anima) y la barra recorría hacia atrás 1 s al cambiar de canción. | Fundido de portadas, título que entra, ecualizador que se congela y baja suave (panel y notch), saltos de la barra sin transición. | prueba en vivo y en el navegador |
| 73 | Iconos | Baja | **Señalado por Jose.** En la barra de tareas y la bandeja seguía viéndose "la imagen vieja": el cuadrado azul noche se perdía en la barra oscura (solo quedaba un punto), la bandeja reducía el icono de 256 px y el icono del exe no se volvía a incrustar al cambiar los PNG (`build.rs` solo se repetía con la configuración). | Logo más luminoso con versión para 16–48 px, imagen propia para la bandeja y `rerun-if-changed=icons`. | prueba en vivo |
| 74 | Conectar (OpenRouter) | Baja | **Encontrado en la prueba en vivo (Linux).** La pestaña del navegador decía "conectado" antes de canjear el código: con un código malo, la página mentía. | La pestaña espera al canje y dice lo que pasó. | prueba en vivo con navegador simulado |
| 75 | Chat (Gemini) | Alta | **Señalado por Jose (registro).** Gemini nunca respondía: el modelo guardado (`gemini-2.5-flash`) ya no existe para cuentas nuevas (404 que nombra a su sucesor). | El modelo retirado o ausente se cambia por uno de la lista del proveedor (o su sugerencia), se guarda y la pregunta se repite. | `a_retired_model_names_its_successor`, `a_sensible_model_is_picked_from_the_providers_own_list` + prueba en vivo (servidor simulado) |
| 76 | Chat | Media | **Señalado por Jose.** "Todas dicen que no tienen saldo": el chat solo enseñaba el motivo de la última IA, y cualquier 429 con "quota" (también el límite del plan gratis de Gemini) se leía como "sin saldo". | Cada IA con su motivo y su arreglo; `insufficient_quota`/sin créditos ≠ `RESOURCE_EXHAUSTED` (esperar) ≠ límite 0 (otro modelo); el plan Pro/Max explicado. | `errors_say_whether_to_try_the_next_ai` (ampliado) + prueba en vivo |
| 77 | GitHub | Media | **Señalado por Jose.** La ficha solo enseñaba repos y estrellas si no había PRs, y hasta 16 llamadas REST cada 90 s; los fallos no quedaban en el registro. | Una consulta GraphQL (PRs con CI y revisión, revisiones, CI de la rama principal), calendario cada 30 min, página propia; fallo registrado una vez por motivo. | `github_reads_pull_requests_reviews_and_repositories`, `github_news_is_what_changed_worst_first_and_never_a_failed_section`, `github_activity_keeps_the_last_weeks_with_their_levels` |
| 78 | UI (vista previa / Wayland) | Baja | **Encontrado al probar.** Con la página haciendo de puntero, pulsar un botón que se reemplaza a sí mismo (la ficha de GitHub abriendo su página) contaba como pulsación fuera y cerraba el panel. | La pulsación cuenta al bajar el botón, como en Rust. | prueba en el navegador |
| 79 | Chat | Media | **Encontrado en la prueba en vivo (Windows).** "Repetir" después de una respuesta fallida volvía a preguntar la pregunta *anterior*: la fallida se había quitado de la conversación y "la última pregunta" era otra. | La pregunta fallida se guarda aparte (también en disco) y es la que se repite o se edita; antes, se comprueba que coincide con la que se ve. | `a_failed_question_is_the_one_asked_again` + prueba en vivo |
| 80 | Chat (Gemini) | Media | **Encontrado en la prueba en vivo (Windows).** Gemini 3.8 Flash contestaba 503 "high demand" durante minutos y el chat pasaba directamente a "está saturada". | Una IA saturada se reintenta una vez a los 2,5 s antes de pasar a la siguiente. | prueba en vivo (el reintento consta en el registro) |
| 81 | Compilación | Baja | **Encontrado en el PC.** El clippy de Rust 1.99 del PC pide `as_chunks` en vez de `chunks_exact` y quita un `format!` inútil que el 1.97 de la nube no veía. | Cambiado; la nube pasa también el clippy de 1.99 para Windows antes de enviar. | `check.cmd` |
| 82 | Chat (campo) | Baja | **Encontrado en la prueba en vivo (Linux).** Con archivos en el campo, el texto de ayuda ("What do you want to know about these files?") ocupaba dos líneas. | Textos más cortos ("Pregunta por estos archivos…"). | prueba en vivo |
| 83 | Archivos | Alta | **Encontrado en la prueba en vivo (Windows).** Solo llegaba la primera descarga y ninguna captura: el archivo se crea vacío y se escribe después; ASTRA lo miraba una vez a los 1,5 s y, como había cambiado, lo descartaba para siempre. | Se mira hasta que su tamaño deja de cambiar (hasta un minuto). Además, un fallo al tratar un archivo ya no puede dejar sordo al vigilante de la carpeta. | prueba en vivo (`files.cmd`; el registro dice "a new file in the drop" para la captura y la descarga) |
| 84 | Archivos | Media | **Encontrado en la prueba en vivo (Windows).** Al llegar una captura, la gota se abría en otra página: se abría antes de que la página supiera qué había llegado (la miniatura aún se estaba haciendo). | La gota se abre después de enviar la lista con lo que llegó. | prueba en vivo |
| 85 | Hoy | Baja | **Encontrado en la prueba en vivo (Windows).** El crédito de Open-Meteo quedaba debajo de los puntos de página y "lun 12 · Todo el…" se cortaba. | Crédito en su propia línea; un evento de todo el día de otro día dice solo el día. | prueba en vivo y en el navegador |
| 86 | Móvil | Media | **Encontrado en la prueba en Linux.** Sin la carpeta de Descargas configurada (XDG), aceptar un envío terminaba en un error 500. | `~/Downloads` de respaldo, y el motivo al registro. | prueba en vivo con el CLI de LocalSend |
| 87 | Móvil (certificado) | Alta | **Encontrado en la prueba en vivo (Windows).** Crear el certificado con `CertCreateSelfSignCertificate` y una clave CNG sin nombre hizo que Windows pidiera una **tarjeta inteligente** (pregunta al proveedor por defecto por la clave). Con la función encendida, a Jose le habría salido ese diálogo. | El certificado se escribe a mano (`astra_core::x509`, DER) y lo firma CNG (`NCryptSignHash`); ningún proveedor se consulta. La sonda tiene un límite de 20 s y anota cada paso. | `a_certificate_and_its_key_are_made` (Linux, con OpenSSL), `der_lengths_and_integers`, la sonda en el PC y el CLI de LocalSend aceptando el certificado nuevo |
| 88 | Instalador (relé) | Alta | **Encontrado en las sondas de la ronda F.** `astra-hook.exe` importaba `VCRUNTIME140.dll` (tauri-build enlaza el runtime de C++ estático solo en `astra.exe`): en un PC sin el Redistributable, los hooks de Claude Code, Codex y Cursor no habrían arrancado. | `static_vcruntime` en `astra-hook` (libvcruntime estático; el UCRT es parte de Windows 10/11). | tabla de importaciones del exe que lleva el instalador + instalación en el PC |
| 89 | Desinstalar | Media | "Eliminar los datos de aplicación" solo borraba la carpeta de WebView2: quedaban los ajustes, el estado, los registros, las copias y las claves de ASTRA en el Administrador de credenciales. | `astra --uninstall-data` desde una copia, con ASTRA ya cerrado (`bundle/nsis/hooks.nsh`): olvida `ASTRA/*` y borra las carpetas; el relé se queda si un agente lo usa; nada al actualizar. | prueba en Linux (HOME nuevo: borra todo; con `~/.claude/settings.json` apuntando al relé, lo deja). En el PC de Jose no se marcó: borraría sus claves |
| 90 | Ajustes | Alta | Abrir Ajustes podía dejar ASTRA bloqueado: el tema se leía con `core.appearance` tomado durante `build()`, que espera al hilo principal; un comando que tocara la apariencia en ese momento esperaba para siempre. | El tema se copia antes de construir la ventana (igual en el setup). | orden de locks revisado + prueba en vivo |
| 91 | Claves | Alta | Un llavero bloqueado al arrancar (Linux) congelaba la gota: cada ventana leía las claves a la vez y se quedaba esperando. | Las lee un hilo cada vez; los demás reciben la última respuesta sin esperar; la lectura del arranque avisa a todas las ventanas. | prueba en Linux |
| 92 | Ajustes (guardar) | Media | Leer, cambiar y guardar en pasos separados: dos cambios casi a la vez (No molestar desde el chat y desde Ajustes, silenciar una app, "Siempre", calendarios, el modelo de una IA, automatizaciones) podían perder uno. | `modify()` / `change_general()`: todo bajo un lock. | revisión del código |
| 93 | Ajustes (archivos editados a mano) | Media | Un modelo de Claude que ASTRA no lista (retirado o escrito a mano) hacía fallar todo cambio de la IA; una regla mala hacía fallar todo guardado de Automatizaciones; pantallas del notch y apps silenciadas sin duplicados ni tope. | Se limpian al leer. | `hand_edited_files_are_cleaned_when_read`, `a_bad_or_doubled_rule_is_dropped_when_read` |
| 94 | Arranque (Linux) | Media | Sin la biblioteca de indicadores (bandeja), ASTRA no arrancaba. | La bandeja es opcional: se registra el fallo y sigue. | prueba en Linux |
| 95 | Agentes | Baja | "Abrir en VS Code" comprobaba la carpeta en el hilo principal (una unidad de red lenta congelaba las ventanas); el relé no se podía cambiar mientras un hook usaba el viejo. | Comando async; el relé nuevo se copia a `.new` y se renombra (en Windows, el viejo a un lado). | revisión del código |
| 96 | Hoy | Media | Un calendario que fallaba una vez perdía sus eventos y avisos hasta la siguiente lectura buena; no se releía tras suspender; el feed se leía entero en memoria; los eventos acabados ocupaban los 30 sitios; los avisos ya dados se repetían al reiniciar. | Últimos eventos guardados por calendario; reintentos a 30 s–5 min; relectura al volver; feed por trozos hasta 8 MB; desde ahora; `state/reminded.json`. | revisión del código |
| 97 | Actualizaciones | Baja | Si la instalación fallaba tras el "adiós", las notificaciones de Windows seguían ocultas y el registro cerrado. | Se deshace. | revisión del código |
| 98 | Avisos (banners de Windows) | Baja | Al volver de suspender se volvían a ocultar los banners aunque la función se hubiera apagado mientras. | Se comprueban la función y la opción antes. | revisión del código |
| 99 | Archivos | Media | Muchas capturas o descargas a la vez: esperas sin tope, la gota se abría por cada una, guardados desordenados, una miniatura fallida no se reintentaba nunca (la clave era solo la ruta), y algunos tipos que ejecutan algo (`.msc`, `.chm`, `.appref-ms`, `.xll`…) se podían abrir. | Como mucho 24 esperando, la gota cada 3 s como mucho, guardados en orden, miniaturas por ruta + tamaño + fecha, 18 extensiones más que nunca se abren. | `programs_are_never_opened_as_files` (ampliado) |
| 100 | Temporizador | Baja | "+1 min" podía pasar de 24 h; el final y un inicio en el mismo instante podían pisarse; en Linux la espera no contaba el tiempo suspendido. | Tope de 24 h, final bajo el lock, esperas de 30 s como mucho. | `lengths_stay_sane` |
| 101 | Archivos (texto de una imagen) | Media | "Copiar texto" de un JPEG, BMP o WebP leía la miniatura de 256 px del shell: apenas salía texto. | `BitmapDecoder` de Windows a tamaño completo. | revisión del código (el PNG de las capturas ya iba así) |
| 102 | Portapapeles | Media | Una app que entrega el portapapeles a demanda (Escritorio remoto, una VM, Excel) congelaba todas las ventanas: se leía en el hilo de la ventana. La comprobación de contenido privado se hacía sin abrir el portapapeles. | Lector en un hilo propio; la comprobación, con el portapapeles abierto. | revisión del código |
| 103 | Chat (pantalla) | Media | Si Windows no podía dejar ASTRA fuera de la captura, la imagen para la IA incluía el propio chat. | Se rechaza la captura y se dice por qué. | revisión del código |
| 104 | Windows nativo y Linux | Baja | Las comprobaciones de silencio/sonidos y la lista de notificaciones corrían en el hilo principal; la primera petición de sesiones multimedia no tenía plazo; la consulta de pantallas fallaba si se enchufaba una a la vez. Linux: `xdg-open`, `xclip`, `wl-copy` quedaban zombis. | Fuera del hilo principal (con un apartamento COM propio); 20 s de plazo; se repite la consulta; se espera a los hijos. | revisión del código |
| 105 | Interfaz | Baja | Una automatización "mostrar página" cambiaba la gota mientras escribías; "Preguntar a la IA" desde Archivos dejaba de ir tras una conversación nueva; parar una respuesta mientras se leían sus archivos no la paraba; contestar una tarjeta de permiso cerraba la siguiente si llegaba en 220 ms; en inglés una ficha decía "Falta la clave"; el aviso de solo lectura enseñaba claves internas. | Cada uno arreglado. | `vitest` + revisión del código |
| 106 | Móvil (enviar) | Alta | La huella del móvil solo se comprobaba en la primera conexión: si esa se cerraba, la siguiente podía ser de otro y recibir la oferta. Cancelar no paraba ni la espera ni la subida; una subida parada esperaba para siempre; el móvil no se enteraba de que se paraba. | Cada conexión se comprueba tras el saludo y antes de escribir nada; Cancelar al momento; 1 min sin avanzar → se para; `/cancel` al móvil; tamaños leídos al enviar. | CLI de LocalSend 1.18.2: llega idéntico |
| 107 | Móvil (recibir) | Media | `register` y los JSON sin tope de tamaño ni de tiempo; conexiones por dirección y dispositivos recordados sin tope; una subida parada no acababa; podían quedar `.part`; respuestas tardías de una sesión vieja tocaban la nueva; dos archivos con el mismo nombre a la vez podían pisarse; "0 guardados" contaba como terminado; el límite del PIN era por dirección. | 16 KB, 15 s, 6 por dirección, 64 dispositivos; 30 s parada → fin; `.part` borrados siempre (y al arrancar); id de sesión comprobado; nombres reservados; "faltan N"; PIN: 10 fallos por minuto en total. | `two_files_with_one_name_never_overwrite_anything` + CLI de LocalSend (sha igual, sin `.part`) |
| 108 | Móvil (encender/apagar) | Baja | Apagar la función (o cambiar el nombre del PC) mientras arrancaba la dejaba escuchando; dos arranques podían cruzarse. | Generación y un arranque cada vez. | revisión del código |
| 109 | Actualizaciones (publicar) | Alta | **Encontrado en la revisión para la beta.** Con `createUpdaterArtifacts`, el CLI de Tauri comprueba la firma con la clave pública de `tauri.conf.json`, que estaba vacía (la de verdad iba en `updater.json`): el instalador se hacía pero sin `.sig` y `publish.cmd` fallaba diciendo "¿contraseña correcta?". | La clave pública en los dos sitios; `publish.ps1` comprueba que coinciden. | `the_update_key_is_the_same_in_both_places` |
| 110 | Actualizaciones (publicar) | Alta | **Encontrado al probar `publish.ps1` con PowerShell 7.** Leía los catálogos con `ConvertFrom-Json`, que rechaza claves que solo cambian en mayúsculas (`Shell` / `shell`): nunca habría publicado. | Las novedades se leen con node (que ya compila ASTRA) y llegan en ASCII. | `publish.ps1` de punta a punta (dos versiones y una repetida) contra una copia local del repositorio |
| 111 | Windows 10 | Alta | Ajustes y el setup pedían Mica, que solo existe en Windows 11: en Windows 10 la ventana quedaba transparente y el texto sobre el fondo de escritorio. | Mica solo con build ≥ 22000 (`astra_platform::os::mica`); si no, ventana y página opacas (`data-mica`). | revisión del código (sin Windows 10 a mano) |
| 112 | Desinstalar | Media | Con "Ocultar los avisos de Windows", desinstalar mataba ASTRA sin su despedida y los avisos de WhatsApp, Teams… seguían ocultos; con "Eliminar los datos" se borraba además el único registro de cómo estaban. | Cada desinstalación (no una actualización) ejecuta `astra --restore-banners` antes de borrar nada; `--uninstall-data` también los devuelve primero. | revisión del código |
| 113 | Reinstalar a mano | Media | Instalar una versión encima ejecuta el desinstalador viejo, que borra la entrada `Run` "ASTRA": "Iniciar con Windows" se apagaba sin avisar. | ASTRA recuerda la elección (`state/autostart.json`) y la vuelve a poner al arrancar si falta (nunca la enciende por su cuenta). | revisión del código |
| 114 | Setup | Media | 760 × 600 fijo: a 1366 × 768 con 125 % o 1080p con 175 % los botones quedaban bajo la barra de tareas. | Tamaño según el área de trabajo, redimensionable, más compacto en pantallas bajas. | revisión del código + Linux |
| 115 | Archivos | Media | OneDrive (archivos "solo en línea") y copias de carpetas viejas se tomaban por capturas o descargas nuevas: la gota se abría una y otra vez, y la miniatura podía descargar el archivo de la nube. | Se ignoran los marcadores de la nube (`RECALL_ON_*`, `OFFLINE`) y lo que se creó y se cambió hace más de 10 minutos. | revisión del código |
| 116 | Actualizaciones | Baja | Solo se buscaba una vez, 45 s después de arrancar: un portátil que no se reinicia no veía nunca la beta nueva. | Cada 6 horas por el reloj real; la gota avisa una vez por versión. | revisión del código |
| 117 | Actualizaciones | Baja | La descarga no tenía límite de tiempo: si se atascaba (wifi, suspensión), cualquier búsqueda posterior decía "ocupado" hasta reiniciar. | Límite de 20 min para la descarga. | revisión del código |
| 118 | Actualizaciones | Baja | La despedida propia sustituía la limpieza del plugin (quedaba un icono fantasma en la bandeja) y cada instalador descargado se quedaba en `%TEMP%`. | `cleanup_before_exit` al final de la despedida; las descargas viejas se borran al arrancar. | revisión del código |
| 119 | Actualizaciones | Baja | Cualquier fallo (404, JSON malo, sin versión para este sistema) se leía como "no se pudo conectar". | Sin conexión / servidor / sin versión para este sistema. | `keys.test.ts` (textos de cada error) |
| 120 | Novedades | Baja | Lo que iba después del guion de la versión se ignoraba: de `beta.1` a `beta.2`, y de `beta.2` a `0.3.0`, no se anunciaba nada. | Orden semver completo; clave `whatsNew.v0_3_0_beta_1`. | `betas_come_in_order_and_before_their_release` |
| 121 | Primer arranque | Media | **Encontrado en la prueba en vivo (Linux).** En una instalación nueva, tras aceptar el aviso salían las "Novedades": elegir el idioma ya había guardado ajustes y el arranque siguiente creía que era una actualización. | Mientras espera el aviso en una instalación nueva, esta versión cuenta como vista. | prueba en vivo |
| 122 | Arranque | Baja | Si ASTRA no podía arrancar (un WebView2 roto), solo quedaba escrito en el registro: el amigo no veía nada. | Un mensaje de Windows dice por qué y dónde está el registro. | revisión del código |
| 123 | Agentes | Baja | Un nombre de usuario con `$` o `` ` `` rompía el hook de Claude Code (comillas de bash sin escapar). | Escapados. | `a_relay_path_with_shell_characters_stays_one_word_for_bash` |
| 124 | Privacidad | Media | La página decía "tus datos… no se envían a ningún sitio" y no contaba el tiempo, los calendarios, las actualizaciones, la IA de respaldo ni la búsqueda web. | Reescrita desde una auditoría del código (cada afirmación con su archivo y línea). | revisión de los textos contra el código |
| 125 | Licencias | Media | Acerca de solo enseñaba un aviso; los de las 445 librerías que van dentro (que sus licencias piden incluir) no estaban. | Lista generada (`tools/release/licenses.py`) y comprobada contra `Cargo.lock` y `package.json`. | `the_open_source_list_matches_the_dependencies` |
| 126 | Publicar | Alta | `publish.cmd` se paraba en el PC de Jose nada más empezar ("RemoteException"): Windows PowerShell 5 convierte cada línea que git y tauri escriben en stderr ("Cloning into…") en un error, y con `Stop` el primero corta el script. La prueba se hizo con PowerShell 7, que ya no lo hace. | git y tauri van por `Native`, con `Continue`, al registro, y se juzgan por su código de salida. | PowerShell 7 imitando a la 5 (errores en stderr y paso de argumentos `Legacy`): falla antes, publica después |
| 127 | Publicar | Alta | El guion de node que lee las novedades llevaba comillas dobles, que Windows PowerShell 5 pasa a node sin escapar: habría fallado tras compilar. | Sin comillas dobles. | la misma prueba (`Legacy`) |
| 128 | Notificaciones | **Alta** | **Reportado por usuarios: "las de Discord no llegan".** Discord usa los avisos de Windows pero **los quita del centro de notificaciones a los 5 s** (`notification.close()` → `ToastNotificationHistory.Remove`; también muchas webs). ASTRA solo tenía la lista de Windows de ese instante: el aviso aparecía y se esfumaba (con "No abrir", ni eso). | ASTRA lleva su propia lista: lo que llegó mientras miraba y Windows pierde antes de 30 s se conserva (hasta descartarlo, 3 días o 100 avisos); lo que se va más tarde (leído en la app, quitado en Windows) desaparece también; lo descartado en ASTRA no vuelve aunque Windows lo liste un momento. Ajustes › Avisos lo explica. | `discord_takes_its_notification_away_after_5_s_and_astra_keeps_it`, `a_notification_the_user_dealt_with_later_goes_away`, `what_was_already_there_is_not_news_and_is_not_kept`, `kept_notifications_expire_and_the_list_is_capped_newest_first` |
| 129 | Notificaciones | Media | Solo se leía el binding `ToastGeneric`; un aviso con plantilla antigua (`ToastText02`, apps de escritorio viejas) se tiraba en silencio. | Si no hay `ToastGeneric`, el primer binding con texto. | revisión del código (Windows) |
| 130 | Notificaciones | Media | Al retirar el permiso en Configuración de Windows, el hilo dejaba de leer pero la lista anterior seguía en la gota hasta reiniciar. | `Reading::AccessLost`: se vacía al momento; la siguiente lectura (si vuelve el permiso) es una foto, no novedades. | `losing_access_clears_everything_and_the_next_reading_is_a_snapshot` |
| 131 | Notificaciones | Baja | El logo de una app que falló una vez (tiempo de espera al iniciar sesión) no se volvía a pedir: tarjetas sin icono toda la sesión. | Tres intentos. | revisión del código |
| 132 | Notificaciones | Baja | Descartar en ASTRA tardaba hasta 1,5 s en reflejarse (siguiente lectura). | Relectura inmediata tras quitar. | revisión del código |
| 133 | Actualizaciones | Media | La despedida llamaba a `cleanup_before_exit`, que en Windows **oculta todas las ventanas** y quita la bandeja; si el instalador no arrancaba (Smart App Control, `%TEMP%` limpiado), ASTRA seguía viva, invisible y sin bandeja. | Antes de ceder al instalador solo se quita la bandeja (lo que evitaba el icono fantasma, #118); si falla, vuelve. | revisión del código y del plugin (`install_inner`: `on_before_exit` → `ShellExecuteW` → `exit(0)`) |
| 134 | Actualizaciones | Baja | "Buscar" decía "ocupado" mientras corría la búsqueda de cada 6 h (hasta 30 s). | Espera a que acabe; solo una instalación en marcha lo rechaza. | revisión del código |
| 135 | Desinstalar | Baja | El gancho `PREUNINSTALL` de Tauri corre **antes** de cerrar ASTRA (`installer.nsi` 2.10.1, líneas 779 y 783), así que los banners se devolvían con ASTRA viva (y creyendo que seguían ocultos). | Devolver banners y borrar datos en `POSTUNINSTALL`, desde la copia del exe hecha en `PREUNINSTALL`, con ASTRA ya cerrada. | plantilla de Tauri |
| 136 | Iniciar con Windows | Media | Apagado en el Administrador de tareas o Configuración › Aplicaciones de inicio, Windows no borra `Run`: lo marca en `Explorer\StartupApproved\Run` (byte 0 impar). ASTRA decía "encendido", y encenderlo de nuevo no servía; `keep_autostart` nunca lo respetaba. | Se lee la marca; encender desde ASTRA la borra (como hace Configuración); apagado por el usuario en Windows, ASTRA lo anota y no lo vuelve a encender. | revisión del código |
| 137 | Sonido (Linux) | Media | `pactl` traduce su salida ("Sink Input #", "Mute: sí"): en un escritorio en español la página de Sonido no listaba apps y el micro nunca estaba silenciado. | `LC_ALL=C`. | revisión del código |
| 138 | Agentes | Media | `plain_command` (Codex `commandWindows`, Cursor) solo entrecomillaba con espacio: un usuario `Ana&Co` cortaba el comando en dos y el gancho nunca corría (y Cursor bloquea el prompt cuyo gancho no contesta). | Siempre entre comillas dobles (cmd y PowerShell). | `commands_suit_each_shell` |
| 139 | Agentes | Baja | El relé se daba por instalado si tamaño y fecha cuadraban: un build anterior del mismo tamaño no se reemplazaba. | Comparado por contenido. | revisión del código |
| 140 | Chat | Media | La búsqueda de archivos guardaba las carpetas vistas en un `Vec` y lo recorría por cada carpeta: en un Documentos de desarrollador (miles de carpetas) se comía el presupuesto de 2,5 s y "no encontraba". | `HashSet`. | revisión del código |
| 141 | Móvil | Baja | `%+1` en una query se leía como el byte 1 (`from_str_radix` admite el signo; el mismo fallo que #33). | Dos dígitos hexadecimales exactos. | `pins_and_queries` |
| 142 | Móvil | Baja | Un nombre con marcas invisibles (`photo\u{202E}gpj.exe` se ve como `photoexe.jpg`) se guardaba tal cual. | Marcas de dirección y anchura cero → `_`; también en el nombre del dispositivo. | `names_are_made_safe` |
| 143 | Registro | Baja | Una clave de Vercel (`vcp_`) fuera de una cabecera `Bearer` iba al registro en claro. | Prefijo en la lista. | `every_kind_of_key_astra_stores_is_masked` |
| 144 | Conectar | Baja | Cualquier `GET /callback` sin `code` (una pestaña perdida) terminaba el inicio de sesión de OpenRouter como "denegado". | Solo `error=` o nuestro `state` sin código cuentan como negativa. | `openrouter_sign_in_and_its_callback` |
| 145 | Temporizador | Baja | Pausar, reanudar y añadir leían y escribían en dos cerrojos: un fin de cuenta entre medias se sobrescribía con un temporizador pausado a 00:00 (#100 solo arregló el otro lado). | Un solo cerrojo. | revisión del código |
| 146 | Chat | Baja | Los adjuntos se leían y codificaban (un PDF de 20 MB) con el cerrojo de la conversación cogido: Ajustes se quedaba quieto mientras tanto. | Codificados antes de cogerlo. | revisión del código |
| 147 | Setup | Baja | "Nada arranca ni sale del PC antes del aviso" dependía solo de la página: los comandos de claves, inicios de sesión, autoarranque y permiso de Windows no lo comprobaban en Rust. | `not_gated()` en los ocho. | revisión del código |
| 148 | Chat (UI) | Media | Responder a una tarjeta de acción cuya pregunta Rust ya no tenía (Detener y luego Permitir) la dejaba girando para siempre. | La respuesta rechazada marca la tarjeta como fallida ("Se detuvo"). | `an answer Rust no longer has settles the card` |
| 149 | Ajustes (UI) | Media | El estado de la página Actualizaciones era de la página: al cambiar de página durante una descarga (hasta 20 min) volvía vacía con "Buscar" activo y perdía el progreso. | Estado y escucha a nivel de ventana. | revisión del código |
| 150 | Ajustes (UI) | Baja | Dos cambios rápidos en una página: la respuesta del primero traía el estado sin el segundo y lo devolvía un instante. | Solo se aplica la respuesta de la petición más nueva. | revisión del código |
| 151 | Agentes (UI) | Baja | "Otra respuesta" escrita y Escape: el texto seguía siendo la respuesta pero no se veía ni había botón para enviarla. | Enviar visible y el texto en el botón. | revisión del código |
| 152 | Paleta (UI) | Baja | Si la lista encogía (la música paró) el resaltado apuntaba a una fila que ya no estaba y Enter ejecutaba la última. | Resaltado acotado a la lista. | revisión del código |
| 153 | Sonido | Baja | El volumen desde el chat tocaba el dispositivo `eMultimedia` y la página de Sonido leía `eConsole`. | Un solo rol. | revisión del código |
| 154 | Gota | Baja | Al soltar el teclado se devolvía el foco a un `HWND` guardado que podía estar cerrado (o reciclado por otra ventana). | Solo si `IsWindow` y visible. | revisión del código |
| 155 | Publicar | Baja | `release.yml` invitaba a dar la clave a GitHub y escribía un `latest.json` en una *release* en borrador que ninguna copia lee. | CI compila builds de prueba sin firmar; `manifest.py` fuera. | revisión del código |
| 156 | Gota / notch | **Alta** | **Reportado por usuarios (sobre todo del notch): "no puedo cerrar pestañas ni minimizar, como si ASTRA se quedara toda la pantalla".** La ventana abarca todo el ancho del monitor y 480 px; es click-through por el estilo `WS_EX_TRANSPARENT\|LAYERED`, que **dos hilos** escribían leyendo-cambiando-escribiendo (el de la gota para el click-through, el de la UI para el teclado): una escritura con lectura vieja pisaba la otra y **toda la franja cogía los clics** hasta el siguiente cambio — en modo notch, hasta que el puntero entrara y saliera del notch. (Un cerrojo alrededor de ambos, lo que había en el árbol del día 17, se habría interbloqueado: `SetWindowLongPtr` desde otro hilo espera a que el hilo de la ventana atienda `WM_STYLECHANGING`.) | Un solo escritor (el hilo de la gota); la UI deja su deseo en `WANT_FOCUSABLE`; `input_style_in_place` se comprueba **en cada tick** y se corrige si no es lo pedido, sea cual sea la causa. El bucle del driver sobrevive a un pánico (deja pasar el ratón y sigue). | revisión del código (tao 0.37 `window_state.rs` incluido); `check.cmd` |
| 157 | Gota / notch | **Alta** | `dragging = botón pulsado && cerca del borde` hacía sólida la franja durante **cualquier** pulsación a < 96 px del borde (clic en una pestaña, arrastre). Las apps que no capturan el ratón perdían la suelta: pestaña que no se cierra, botón que no actúa. Y un "tap" podía contarse en el mismo tick en que la gota se volvía sólida, cuando Windows ya le había dado la pulsación a la app de debajo (acción doble). | Una pulsación es de quien tenía la ventana debajo al bajar el botón: transparente → de la app, suelta incluida; sólida → de ASTRA. Un archivo arrastrado desde abajo sigue encontrando la gota (destino OLE). | `a_press_the_app_underneath_got_never_makes_the_window_take_the_mouse`, `a_file_dragged_up_from_below_finds_the_drop` |
| 158 | Gota | Media | La gota sigue al puntero: al llegar al borde está siempre debajo de él, y un clic a ≤ 14 px (lanzar el ratón arriba y pulsar una pestaña de un navegador maximizado) abría la gota en vez de la pestaña. | Sobre una ventana cuyo marco llega al borde (`EdgeHit::flush_top`: maximizada, anclada arriba, sin borde; nunca el escritorio) la gota cerrada toma el clic solo tras posarse 260 ms (±5 px); el notch y el panel abierto no esperan (ADR 0019). | `over_a_window_whose_tabs_reach_the_edge_the_drop_waits_to_be_rested_on`, `caption_buttons_are_always_the_windows` |
| 159 | Novedades | Media | Tras cada actualización el panel de novedades se abría **anclado** (`pinned`): ni temporizador ni clic fuera lo cerraban, solo su botón. En modo notch, 520 px sobre las pestañas del centro de la pantalla de todos los usuarios. | `stay`: un clic fuera lo cierra y cuenta como leído (también si la página de novedades pasó a ser la actual un instante después de abrirse). | revisión del código |
| 160 | Gota (UI) | Baja | Una vista sugerida con el panel abierto (una respuesta del chat, un archivo que llegó) se tomaba al cerrarse y se perdía en el paso por `hidden`. | Se conserva a través de `hidden`. | revisión del código |
| 161 | Chat (UI) | Media | `stay` con solo tener conversación (que se conserva horas): el panel abierto en el chat no se cerraba solo nunca; con el tope nuevo, 3 min sobre las pestañas. | Se queda mientras escribes, mientras llega la respuesta y 90 s después (`recent`), con adjuntos o borrador; nunca por el historial. | `an answer counts as recent for a while…` |
| 162 | Agentes (UI) | Baja | Un diff abierto seguía abierto con el panel cerrado: la siguiente apertura era `stay`. | Se cierra con el panel. | revisión del código |
| 163 | Agentes (UI) | Baja | El cierre que sigue a responder una aprobación/pregunta se cancelaba al desmontar la tarjeta (se va en 170 ms, antes de los 220): el panel se quedaba abierto en la siguiente vista. Y sin cancelarlo, cerraba una pregunta pendiente que había sustituido a la aprobación. | No se cancela; solo cierra si no queda ninguna tarjeta (aprobación o pregunta) esperando. | revisión del código |
| 164 | Paleta (UI) | Baja | Abierta con el atajo y luego Alt+Tab: se quedaba abierta (con el teclado reclamado) hasta un clic cerca. Una primera versión miraba `activeElement`, que no cambia al perder la ventana el foco. | Se cierra cuando el documento pierde el foco (`document.hasFocus()`). | revisión del código |
| 165 | Pantallas | Media | Al pasar la ventana a un monitor con otra escala, tao la redimensiona al recibir `WM_DPICHANGED` (conserva el tamaño *lógico*) sobre un tamaño que ya era físico: ventana al doble (150 % junto a 100 %: la gota faltaba de un tercio de la pantalla) o a dos tercios. `in_caption_buttons` usaba el DPI de la ventana ajena (una app no consciente del DPI se dibuja a 96 y se estira). | Tras tao, se vuelve a poner el rectángulo pedido (`reapply_placement`); botones con la escala del monitor. | revisión del código (tao `WM_DPICHANGED`) |
| 166 | Pantallas | Baja | Tras `activate()` (otro monitor, otra escala) la forma reportada para el emplazamiento anterior seguía valiendo unos fotogramas, con `local` ya en coordenadas del nuevo: ventana sólida donde no había nada. | Cada emplazamiento lleva número; la forma dice para cuál se dibujó y solo se aplica la suya (vale como latido igualmente). | revisión del código |
| 167 | Pantallas | Baja | Con la barra de tareas arriba, la ventana y el notch se dibujaban sobre ella (el botón Inicio en el centro de Windows 11). | La gota cuelga del borde del área de trabajo (`edge_top`). | `a_taskbar_docked_at_the_top_pushes_the_edge_down` |
| 168 | Gota | Media | Si el renderer caía o un script se colgaba, la última forma reportada seguía cogiendo clics; un `throw` en un tick del bucle de fotogramas paraba el bucle para siempre (gota congelada a medias); un informe de forma antiguo podía adelantar a uno nuevo (comandos asíncronos). | La página repite su forma cada 2 s; a los 12 s de silencio (asentados 4 s tras mostrar o despertar) su forma no coge nada; a los 150 s se recarga (una vez cada 2 min). Informes numerados por página y secuencia; el bucle sobrevive a un tick que falla. | revisión del código |
| 169 | Gota | Baja | Tras cerrarse el panel, la forma reportada era el panel encogiéndose (300–500 ms): un clic en esa huella (a ≤ 14 px) lo reabría en vez de llegar a la app. | 400 ms tras cerrarse, la forma no coge nada. | `the_panel_shrinking_away_takes_nothing` |
| 170 | Gota | Baja | `bubble_set_expanded` no llevaba número de página: un `expanded=true` tardío de una página sustituida (recarga) dejaba el panel "abierto" para Rust sin nada dibujado (sin `edge_hit`, sin reposo, sin ocultar bajo pantalla completa, sin "tap"). | Por página, como la forma. | revisión del código |
| 171 | Gota | Baja | Latente: cualquier `set_*` de tao sobre la ventana rehace `GWL_EXSTYLE` desde sus propios flags (sin `TOOLWINDOW`/`NOACTIVATE`/click-through), y la comprobación por tick solo corría con `self.visible`; una ventana mostrada a espaldas del driver quedaría visible, sólida y sin vigilancia. | Si Windows la tiene visible y el driver no: se oculta y deja pasar el ratón. | revisión del código |
| 172 | Gota | Baja | El driver tomaba `core.general` en cada tick y Ajustes lo guarda **con `fsync` bajo ese cerrojo** (disco y memoria de acuerdo): un cambio de ajuste desde el panel (No molestar) paraba el tick decenas de ms con la ventana como estuviera. | Copia por ronda con `try_lock` (si alguien guarda, vale la anterior). | revisión del código |
| 173 | Pantallas | Baja | `relayout()` llamaba a `home()` con `self.active` indexando el layout viejo: podía elegir un monitor válido pero equivocado. | `active = again` antes. | revisión del código |
| 174 | Gota | Baja | `in_caption_buttons` asumía la esquina superior derecha: con `WS_EX_LAYOUTRTL` (árabe, hebreo) los botones están a la izquierda. | Según el estilo. | revisión del código |
| 175 | Gota (UI) | Baja | `shapeBounds` incluía las orejas (`f`) también con la parte de arriba redonda (separación > 0, por defecto 3 px), donde `shapePath` las quita: 12 + 8 px de más a cada lado del panel cogían el ratón. | Mismo criterio que `shapePath`. | revisión del código |
| 176 | Chat (UI) | Baja | `onFocus={takeKeyboard}` en el campo: al abrir la paleta, la activación de la ventana re-despachaba `focus` al campo del chat (aún montado 170 ms) y el chat reclamaba el teclado; al desmontarse lo soltaba y devolvía el primer plano a la app anterior con la paleta abierta. | Fuera (bastan `onPointerDown` y `focusRequested`). | revisión del código |
| 177 | Chat | Baja | `start` guardaba la tarea **después** de arrancarla: una que fallaba al instante (sin clave) no se encontraba en su hueco y quedaba una tarea terminada guardada: "escribiendo" para siempre y la conversación no se olvidaba. | El hueco se toma antes de arrancar. | revisión del código |
| 178 | Notificaciones | Baja | Un aviso que su app sustituye por otro igual (un chat que pasa de "1 mensaje" a "2 mensajes": mismo app, mismo título, id nuevo) se conservaba como duplicado; y si quitar y poner caían en lecturas distintas, el duplicado se quedaba para siempre. | Una nueva del mismo app y título **mientras la anterior es joven (< 30 s)** la sustituye, conservada o no; pasada esa edad es otro mensaje. El reloj del libro es monótono (no la hora del sistema). Al retirar el permiso se olvida también lo descartado (los ids empiezan de cero). | `a_notification_its_app_replaced_with_a_newer_one_is_not_kept_as_a_duplicate` |
| 179 | Setup | Media | Antes del aviso, el setup podía llamar a `settings_set("features")` (arranca el lector de avisos, escuchas, el teléfono) y `open_settings` (Ajustes, cuyos comandos llegan a la red y al Administrador de credenciales) sin pasar por la puerta. | Con la puerta cerrada solo `general` y `appearance` desde el setup, y de `general` solo se aplica el idioma; `open_settings` pide la puerta. | revisión del código |
| 180 | Arranque | Media | Sin WebView2 (quitado por un "debloat") ASTRA moría en silencio (la ventana se crea dentro del `setup` de Tauri, cuyo fallo es un pánico sin consola); si no se podía crear la carpeta de datos (antivirus "acceso controlado a carpetas", disco lleno) arrancaba sin poder guardar nada, ni la aceptación del aviso (que volvía a pedir cada vez). | Las dos cosas con un aviso (es/en) y salida limpia. | revisión del código |
| 181 | Setup | Media | Si la ventana del setup no podía crearse con la puerta cerrada, no había nada más (ni gota ni bandeja): proceso invisible sin salida; un segundo arranque solo volvía a intentarlo. Y si la aceptación no se podía escribir, la página se quedaba en "Preparando…" para siempre. | Aviso y salir; la página dice por qué no se guardó y deja reintentar. | revisión del código |
| 182 | Actualizaciones | Baja | Cualquier error en la búsqueda automática (también 404 del manifiesto o "sin build") dejaba `last = None`: 144 peticiones al día a GitHub por usuario. Antes, al revés: un fallo de red contaba como búsqueda hecha (seis horas sin volver a mirar). El progreso se emitía por trozo (cientos de eventos por MB: tartamudeo en PCs lentos) y el barrido de `%TEMP%` corría en el hilo de la UI. | Solo un error de red deja de contar; progreso a 8 Hz; barrido en su hilo; un 200 que no es el manifiesto cuenta como "server". | revisión del código |
| 183 | Iniciar con Windows | Baja | `keep_autostart` solo reponía la entrada si faltaba; una entrada que apuntaba a una copia movida o desinstalada no arrancaba nada. Una primera versión la reescribía si no coincidía con el exe actual: un build de desarrollo junto al instalado le habría robado el arranque. | Se repone si falta o si el programa registrado ya no existe. | revisión del código |
| 184 | Ajustes | Baja | La ventana de Ajustes medía 920 × 640 fijos: en un portátil 1366 × 768 al 125 % (576 px lógicos bajo la barra) no cabía. | A medida de la pantalla (mín. 640 × 440). | revisión del código |
| 185 | Gota (Wayland) | Baja | Con el puntero de la página, una pulsación sobre el contorno del panel abierto fuera de su contenido (los primeros 200 ms, las orejas) contaba como "tap" y lo colapsaba, anclado incluido. | Una pulsación en cualquier punto del panel abierto es del panel. | revisión del código |
| 186 | Archivos (UI) | Baja | `fileArrived` elegido con el archivo ya quitado abría una página vacía. | La lista mientras no hay archivo recién llegado. | `the file that just arrived is shown while there is one, the list after` |
| 187 | Gota (UI) | Baja | `presenceChanged` avisaba a la app antes de arrancar el temporizador lento: un oyente que lanzara dejaba un panel abierto sin el temporizador que lo cierra. | Temporizador primero; el oyente, protegido. | revisión del código |
| 188 | Ajustes (UI) | Media | Con el texto al 150 % (Accesibilidad, nuevo) la ventana de 920 px lógicos quedaba en 613 y una fila con un control segmentado de cinco opciones dejaba al texto una letra por línea; el pulgar del segmentado se quedaba donde se midió antes del reflujo. | La ventana de Ajustes y la del setup crecen con el tamaño del texto (920 × 640 × escala, hasta lo que quepa en la pantalla; nunca se encogen); con poco sitio (`@container ≤ 560 px`) la fila apila el control debajo de sus palabras a todo el ancho; el pulgar se recoloca con un `ResizeObserver`; los nombres de la barra lateral no parten en dos líneas. | Linux en vivo (captura al 150 %) |
| 189 | Setup (UI) | Baja | Los pasos del setup no tenían transición: `setup-in` animaba `.setup-main`, que se monta una vez, y cada paso aparecía de golpe. | Cada paso es un elemento nuevo (`<Show keyed>`) que entra desde el lado hacia el que se va (atrás, desde la izquierda) con la curva de las vistas del panel. | revisión del código; Linux en vivo |
| 190 | Movimiento | Baja | El movimiento reducido de ASTRA (Ajustes, no el de Windows) solo llegaba al panel: Ajustes y el setup seguían animando páginas y pasos (sus CSS solo miraban `prefers-reduced-motion`); la paleta animaba sus filas también con movimiento reducido. | `data-reduced` en la raíz de Ajustes y del setup con la misma regla que la gota (preajuste o Windows si se sigue), y reglas `:root[data-reduced]` en cada animación; la paleta incluida. | revisión del código |
| 191 | Gota (UI) | Baja | El tema de la gota (`data-theme` y los tokens `--astra-*`) se aplicaba solo al arrancar: un cambio de tema en Ajustes no llegaba al panel hasta reiniciar. | Se aplica también con cada `settings-changed`. | revisión del código |
| 192 | Notch (UI) | Baja | `.act-status` y `.ag-dot` decían el estado solo por el color (naranja = te necesita, verde = hecho, rojo = error): con daltonismo, indistinguibles. | Cada estado tiene además una forma (máscaras SVG en `--shape-*`): check, aspa, «!», «?», barras de pausa, anillo, diana; el trabajo sigue siendo el punto que respira. | página de desarrollo `ui/dev/activity.html`; capturas |
| 193 | Ajustes (Rust) | Baja | `PAGES` (las páginas que el panel puede pedir) no conocía `accessibility`: `openSettings("accessibility")` habría abierto General. | Añadida; `MOVED.motion` lleva a Accesibilidad. | revisión del código |
| 194 | Hoy (UI) | Baja | Con el reloj de 12 h ("10:42 PM") la hora de Hoy se partía en dos líneas: `.clock-time` podía encoger y envolver. | `white-space: nowrap; flex: none` en la hora; la página con tiempo tiene su propia cabecera | Captura en el navegador (`?today`, `en-US`) |
| 195 | Notch/isla (UI) | Baja | El destello de la gota (`spec`, ronda K) se dibujaba también sobre el notch y la isla cerrados: una mancha clara en medio de la píldora. | El destello es solo de la gota (`bubble`); la luz suave (`sheen`) sí queda, como cristal | Capturas del notch y la isla con letra |
| 196 | Notch/isla (UI) | Media | Con música sonando, un clic en la píldora que enseñaba un aviso pendiente (rayo verde: una nota de automatización, un recordatorio, notificaciones sin leer) abría la música: «Un clic abre la música» mandaba sobre lo que el usuario estaba mirando. | En el notch y la isla, un aviso pendiente se abre con el clic (`tapChoice(…, waiting)`); la música sigue en la burbuja de la isla partida o a una página | `on the notch or the island, a click opens the note the pill shows`; en vivo en Linux con MPRIS simulado |

Mejoras de la misma revisión (ronda I): la página del aviso dice por qué no se guardó la aceptación; una vista `stay` se cierra como mucho a los 3 min sin el puntero (`even a panel that asks to stay closes…`); la consulta a la ventana bajo el puntero se repite a los 4 px (no a 1) o 150 ms.

Mejoras de la misma revisión (ronda H): el chat no arrastra abajo mientras lees (solo sigue si estabas al final o acabas de preguntar); Detener antes de la primera palabra no deja una burbuja vacía (`stopping before a word came leaves no empty bubble`); "hace 3 min" se actualiza cada medio minuto; Escape vacía la búsqueda de Ajustes; `MAX_TOKENS` 4096 → 8192 (respuestas largas sin "cortada"); una app de la Tienda a pantalla completa (`QUNS_APP`) cuenta como presentación; apps del menú Inicio sin duplicar por id (dos VS Code).

## Lo que se revisó y está bien

- Ningún guard de `parking_lot` cruza un `.await`; no hay inversión del orden de los locks.
- Tamaños de estructuras Win32 (`cbSize`/`dwSize`), liberación de recursos (`LocalFree`, `CloseHandle`, `CredFree`), hooks y portapapeles en el hilo de la ventana.
- La pipe de agentes: DACL `D:P(A;;GA;;;SID)` + `first_pipe_instance` + `reject_remote_clients`, y el relé comprueba el SID del servidor.
- Plazos encadenados del relé (108 s + 0,8 s < 110 s < 120 s del hook).
- Los 60 comandos del puente de la UI están registrados en Rust con los mismos argumentos; los catálogos `es-ES` y `en-US` tienen las mismas claves y marcadores.
- CSP estricta, sin `innerHTML`; `open_url` solo abre https de los servicios integrados; el chat solo lee archivos que el usuario dio (soltados, elegidos en el diálogo o capturas propias).

## Límites conocidos

- Los formatos de respuesta de los servicios (Stripe, Vercel, Cal.com, Resend, Notion, n8n, GitHub) y de las IAs se probaron con datos de su documentación, no contra cuentas reales (no se usan claves del usuario en las pruebas).
- `RequestAccessAsync` (permiso de notificaciones de Windows) sigue esperando sin plazo: es el diálogo de consentimiento y se espera al usuario, fuera del hilo de la UI.
- Linux sigue en beta (ADR 0009): sin notificaciones, atajos globales ni historial del portapapeles.
- Acciones del chat (ADR 0014): en Linux no hay páginas de Configuración ni captura como acción (la página tendría que esconderse); el volumen necesita `wpctl` o `pactl` y el portapapeles `wl-copy`, `xclip` o `xsel`. La búsqueda de archivos es propia (2,5 s como mucho, tus carpetas): no usa el índice de Windows. Las apps no muestran icono en Linux.
- En X11 (Xvfb), un clic muy corto en la gota puede no contarse (se lee el botón por sondeo); con un clic normal funciona.
- Móvil (ADR 0015): con el TLS del sistema no se puede fijar el certificado del otro durante el saludo; se comprueba en su primera respuesta, antes de ofrecerle nada. Enviar a un móvil que pide PIN no está hecho. El iPhone solo recibe con LocalSend delante. En Windows la parte de red se probó con la sonda en local; contra un móvil de verdad, falta la prueba de Jose.
- Las copias del notch en otras pantallas son la forma en reposo: no enseñan la música ni los avisos (eso lo hace el notch de la pantalla donde está el ratón).
- Instalador sin firmar (ADR 0016): descargado de internet, SmartScreen avisa la primera vez ("Más información" → "Ejecutar de todas formas").
- "Eliminar los datos de aplicación" al desinstalar se probó en Linux, no en el PC de Jose (borraría sus claves de verdad).
- Linux: al arrancar, la detección de X11 y `pactl` corren aún en el hilo de GTK (un `pactl` colgado retrasa la primera ventana); `settings_set` sigue siendo síncrono en el hilo principal (las claves ya no lo bloquean).
- Tamaño del texto (ADR 0020): el panel de la gota lo acota a 150 % aunque Windows esté al 225 %, y la escala baja sola si una vista alta no cabe en la ventana de 480 px; el notch y la isla cerrados (28–30 px) no escalan. Con un tema de contraste de Windows la gota conserva su paleta (negra o blanca) y sube su contraste; Ajustes y el setup toman los colores del sistema. En Linux no hay "aspecto del sistema": texto 100 %, sin tema de contraste, transparencia activa, sin acento (se usa el azul de ASTRA).
- Beta sin firma de código: SmartScreen avisa ("Más información" → "Ejecutar de todas formas") y, en un Windows 11 recién instalado con **Smart App Control** activado, Windows puede bloquear ASTRA sin dejar abrirla (solo lo evita un certificado).
- Sin probar en un PC real: Windows 10 (Mica, permiso de notificaciones), pantallas con escalas distintas al pasar la gota de una a otra.
- Notch (#156–158): el notch cubre 184 × 36 px del centro superior de su pantalla y lo que queda debajo (una pestaña del navegador, el título de una ventana pequeña) no se puede pulsar, como con un notch de verdad; la gota, que sigue al puntero, no tiene ese límite. La gota cerrada sobre una ventana maximizada necesita que el puntero se pose 260 ms: un clic al llegar es de la pestaña.
- Página muerta (#168): un renderer caído deja de coger clics a los 12 s y se recarga a los 150 s; no se engancha `ProcessFailed` de WebView2.
- Notificaciones (#128): ASTRA no puede saber si un aviso que Discord borra a los 5 s se leyó en Discord; se queda hasta que el usuario lo descarta (o 3 días). Un aviso que el usuario quita en el centro de Windows en sus primeros 30 s también se queda. Un aviso que una app quita antes de la siguiente lectura (1,5 s) no se ve. Apps que dibujan sus propios avisos (sin pasar por Windows: Steam, juegos) o configuradas en Windows para no ir al centro de notificaciones no se pueden leer.

## Pruebas en vivo

### Ronda de ADR 0020 en Linux (Xvfb + openbox + xcompmgr, X11; HOME de pruebas)

| Prueba | Resultado |
|---|---|
| Isla: reposo, hover, abrir | ✅ Píldora negra 160 × 30 a 7 px del borde; se hincha 8 px al pasar el ratón; se abre en un panel flotante con las cuatro esquinas a 30 px y el contenido (Hoy) dentro; al cerrarse vuelve a la píldora con rebote |
| Ajustes › Gota: tres tarjetas con preview | ✅ Gota, Notch e Isla dibujadas con la silueta real; la elegida se ve abierta; la que está bajo el ratón se despierta; "Gota" atenuada en Wayland |
| Setup › "¿Gota, notch o isla?" | ✅ Las mismas tarjetas; elegir una cambia la forma al momento |
| Accesibilidad: página | ✅ Texto (Como Windows / 100 / 115 / 130 / 150 %), Contraste y transparencia (cuatro interruptores con el estado de Windows en su descripción), Movimiento (mudado de Apariencia); Apariencia enlaza con "Abrir Accesibilidad" |
| Texto al 150 % | ✅ Ajustes se abre a 1380 × 960 (crece con la escala; en una ventana de 920 las filas con segmentado apilan el control debajo); el panel de la isla se dibuja a 1,5× con su contenido ampliado (zoom del panel, forma a juego); el notch cerrado no cambia |
| Aumentar el contraste | ✅ Ajustes: bordes de grupo y separadores visibles, texto secundario más claro; panel: fecha y puntos de página más legibles (`--ct` 1,5, `--cl` 2) |
| Gota blanca | ✅ Isla y panel en #f2f2f5 con texto negro; el botón primario invertido (negro con texto blanco); el trazo del contorno a 0,16 |
| Formas de estado (`ui/dev/activity.html`) | ✅ check, aspa, «!», «?», barras de pausa, anillo y diana en ambos tonos; tiempo con icono y grados; batería con nivel, roja al 12 %, verde cargando |
| Catalán | ✅ Ajustes entero en catalán (títulos, filas, barra lateral, "Quant a"), con las palabras de Linux; el panel con "Divendres, 30 d'octubre"; `Català` en el selector de idioma |
| Cascadas y pasos | ✅ Grupos de Ajustes entran escalonados tras el título; los pasos del setup se deslizan desde el lado hacia el que se va |
| No probado en Linux | El acento de Windows, el tema de contraste y el tamaño de texto del sistema (`UISettings`/`AccessibilitySettings`: solo Windows; en Linux valen los valores por defecto); los espejos en blanco (solo Windows); el tiempo real en el notch (sin ciudad configurada en la prueba) |

### Ronda de ADR 0020 en Windows 11 (el PC de Jose)

| Prueba | Resultado |
|---|---|
| `sync.cmd` (cea8f9b) | ✅ bundle verificado, `HEAD is now at cea8f9b`, push a GitHub |
| `check.cmd` (cea8f9b) | ✅ npm ci, tsc, 150 tests de UI, fmt, clippy (Rust 1.99, Windows), 263 tests de Rust, `tauri build` (162 s), relé presente: RESULT OK |
| En vivo (acento, contraste, tamaño de texto de Windows, espejos blancos, actualización desde la beta.3) | Pendiente: su beta.3 instalada se actualizará a la beta.4 cuando Jose la publique con `publish.cmd`; la primera prueba real de `UISettings` es su propio PC |

### Ronda de ADR 0017 en Linux (Xvfb + openbox + xcompmgr, X11; HOME nuevo y uno de antes)

| Prueba | Resultado |
|---|---|
| Instalación nueva | ✅ solo el setup con dos pasos (idioma y aviso), sin "Saltar"; no arranca nada más (el registro no tiene ni el relé ni ningún servicio) |
| Aviso | ✅ en el idioma elegido, con las palabras de Linux (llavero, rutas); "Aceptar y empezar" apagado hasta marcar la casilla |
| Aceptar | ✅ `consent.json` escrito, ASTRA se reinicia, arranca entero (relé, gota) y el setup sigue en "¿Gota o notch?" (paso 2 de 6) |
| Cerrar sin aceptar | ✅ "notice not accepted: ASTRA closes"; el proceso termina |
| Usuario de antes | ✅ el aviso solo (paso 1 de 1); al aceptar arranca y enseña las novedades de 0.3.0-beta.1 |
| Acerca de | ✅ Beta, versión, JoseGR, compilación (commit y fecha), sistema, enlaces; "Abrir" de Privacidad lleva a la página |
| Privacidad y seguridad | ✅ tablas de lo que sale y lo que se queda, seguridad y borrar, con las rutas de Linux |
| `publish.ps1` (PowerShell 7, repositorio local) | ✅ dos versiones seguidas: instalador, firma, `NOTES.md`, `latest.json` (válido, con las novedades), `index.json` con las dos (la nueva primero), página con las dos filas y `LICENSE` propia; una versión ya publicada se rechaza |

### Ronda de ADR 0016 en Windows 11 (el PC de Jose como un PC nuevo: su carpeta de ASTRA apartada con copia; Ejecutar al inicio no existía)

| Prueba | Resultado |
|---|---|
| `installer.cmd` | ✅ `ASTRA_0.2.0_x64-setup.exe`, 7,2 MB; el `installer.nsi` generado lleva las imágenes, español e inglés, los hooks y el bootstrapper de WebView2; `astra-hook.exe` ya no importa `VCRUNTIME140.dll` |
| Instalar | ✅ en español, con la imagen de ASTRA; en `%LOCALAPPDATA%\ASTRA` sin pedir administrador; WebView2 saltado (ya estaba); página final con "Ejecutar ASTRA" y el acceso en el escritorio |
| Setup | ✅ sale solo al abrir: "Español — Recomendado · es el idioma de tu Windows"; Gota; Funciones (Notificaciones y Móvil apagadas); Iniciar con Windows → la clave `Run` "ASTRA" apunta al exe instalado; tema Claro y vuelta a Sistema al momento; IA: Claude, OpenAI y Gemini salen conectadas (sus claves siguen en el Administrador de credenciales); "Empezar" cierra la ventana y la gota sale con la música |
| Tras el setup | ✅ `state/setup.json` hecho, ajustes creados, relé en `bin`, 5 claves de ASTRA |
| Desinstalar (sin "Eliminar los datos") | ✅ en español; "¡ASTRA está abierto! Pulse Aceptar para cerrarlo" lo cierra; después no quedan el programa, el desinstalador, los accesos, la entrada de Aplicaciones ni la clave `Run`; quedan los datos y las 5 claves |
| Devolver lo de Jose | ✅ su carpeta vuelve igual que la copia (33 archivos, mismos tamaños y fechas); al arrancar su versión de desarrollo, `setup.json` se apunta como hecho y el setup no sale |
| SmartScreen | No salió: el instalador se hizo en el mismo PC (sin marca de internet). Descargado, sí saldrá (sin firma) |

### Ronda de ADR 0016 en Linux (Xvfb + openbox + xcompmgr, X11; HOME nuevo)

| Prueba | Resultado |
|---|---|
| Setup | ✅ sale en el primer arranque; idioma recomendado según `LANG`; la ventana y su título cambian de idioma al momento; los seis pasos; "Saltar" y "Empezar" lo apuntan como hecho y no vuelve a salir; Ajustes › General › "Repetir" lo abre otra vez |
| Usuario de antes (ajustes existentes) | ✅ no sale |
| `astra --uninstall-data` | ✅ borra ajustes, estado, registros y copias; con un hook de Claude Code apuntando al relé, el relé se queda |
| Móvil tras los arreglos 106–108 | ✅ contra el CLI de LocalSend 1.18.2 en los dos sentidos: recibido con el mismo SHA-256 y sin `.part`; enviado por la conexión comprobada, idéntico |

### Ronda de ADR 0015 en Windows 11 (el PC de Jose, dos pantallas; ajustes comparados con la copia al terminar)

| Prueba | Resultado |
|---|---|
| Sonda (`probe.cmd`) | ✅ OCR en es-ES, carpetas, sesiones de audio, nombres de monitores (XG27ACDMS, VG279QM1A); TLS del móvil: certificado CNG, servidor y cliente Schannel (TLS 1.2), misma huella, 58 ms |
| Notificaciones | ✅ la nueva sola (Abrir · × · Ver todas), lista por app, abrir su app, silenciar, borrar un grupo |
| Clic en el notch | ✅ abre la música si suena; si no, la primera página |
| Temporizador | ✅ 1 min, anillo en el notch, la gota se abre al acabar |
| Sonido | ✅ Steam a 48 % y vuelta a 100 % sin tocar el resto |
| Archivos (`files.cmd`) | ✅ tras los arreglos 83–84: la gota se abre en "Captura nueva" (con miniatura) y luego en "Descarga terminada"; "Copiar texto" → 69 caracteres; arrastrada al Bloc de notas, se abre como pestaña |
| Hoy | ✅ buscar "Sevilla" (6 resultados), tiempo 30° con su icono, calendario público de festivos → "lun 12 · Día de la Hispanidad"; crédito sobre los puntos (arreglo 85); ciudad y calendario quitados al terminar |
| Pantallas del notch | ✅ "Las que elija" con las dos pantallas por su nombre; la copia en reposo en la segunda; al ir con el ratón, la gota se abre allí y la copia pasa a la principal; devuelto a "Principal" |
| Novedades | ✅ al arrancar 0.2.0 sobre la instalación de 0.1: "Novedades de ASTRA 0.2.0" con sus 8 líneas, "Entendido" la guarda; `version.json` vuelto a 0.1.0 para que Jose la vea |
| Rendimiento (`perf.cmd`, en reposo 31 s) | CPU 0,11 % de todo el PC (16 núcleos); memoria privada 264 MB (working set 488 MB), ASTRA + 7 procesos de WebView2 |
| Móvil | Apagado (de serie): encenderlo abre el aviso del Firewall de Windows, que decide Jose. Probado con la sonda en local |
| Encontrado | ⚠ La primera sonda abrió el diálogo "Tarjeta inteligente" de Windows: `CertCreateSelfSignCertificate` pregunta al proveedor por defecto. Corregido (fa2054e): el certificado se escribe a mano y lo firma CNG; la sonda ya no pregunta nada y tiene un límite de 20 s |

### Ronda de ADR 0015 en Linux (Xvfb + openbox + xcompmgr, X11; contra el CLI de LocalSend 1.18.2 compilado de su código)

| Prueba | Resultado |
|---|---|
| Sonda TLS del móvil (`astra --probe`) | ✅ certificado nuevo, servidor y cliente con él, misma huella |
| Encender Móvil | ✅ certificado hecho una vez (la clave al llavero), puerto 53317, multicast en la interfaz |
| CLI → ASTRA, 2 archivos | ✅ el CLI encuentra ASTRA y comprueba su huella; tarjeta "quiere enviarte 2 archivos"; Aceptar; archivos idénticos (`cmp`) en `Descargas/ASTRA`; "2 archivos recibidos" con Mostrar / Ver en Archivos |
| CLI → ASTRA, mensaje | ✅ "Mensaje de CLI de prueba" con Copiar y Cerrar |
| CLI → ASTRA, Rechazar | ✅ el CLI dice "Declined" |
| ASTRA → CLI (desde Archivos, el botón del móvil) | ✅ el CLI aparece en la lista; con su certificado de cliente obligatorio (LocalSend 1.18), lo recibe entero |
| Reinicio | ✅ el mismo certificado (no se crea otro) |

### Ronda de ADR 0014 en Windows 11 (el PC del usuario; Claude y OpenAI sin créditos de API, responde Gemini)

| Prueba | Resultado |
|---|---|
| `check.cmd` | ❌ 0f94674: clippy 1.99 (defecto 81) · ✅ b0cd514 |
| "Ábreme la calculadora" | ✅ Gemini 3.8 Flash pide `open_app`; tarjeta "Abrir Calculadora" con el icono real de la app; al permitir se abre la Calculadora y Gemini contesta "Ya he abierto la Calculadora." (la llamada vuelve con su firma de pensamiento). 164 apps en la lista de Inicio |
| Gemini saturado (503 "high demand", también con 3.7 Flash) | Encontrado (defecto 80): reintento una vez, en cualquier ronda |
| "Repetir" tras un fallo | Encontrado (defecto 79) con 0f94674; ✅ con b0cd514 se repite la pregunta que falló |
| "Busca en mi ordenador el archivo ASTRA_ARCHITECTURE" | ✅ 2 resultados en 0,48 s (Descargas y Escritorio › Astra), sin entrar en `node_modules` ni `target`; "Mostrar en su carpeta" abre el Explorador con el archivo seleccionado |
| "Abre la configuración de Bluetooth" + **Siempre** | ✅ `ms-settings:bluetooth` abre Configuración › Bluetooth y dispositivos; Ajustes › IA marca "Siempre" para ese tipo y ofrece "Volver a preguntar" (devuelto a "Preguntar") |
| Volumen sin cambiarlo (`change: 0`) | ✅ Core Audio: "100 %, silenciado"; el volumen y el silencio quedan como estaban |
| Ajustes › IA › Gemini › Modelo | Encontrado: la lista incluía modelos de voz (`…-tts`); ahora solo los de chat |
| Ajustes del usuario | ✅ Iguales a la copia salvo el modelo de Gemini, devuelto a `gemini-3.8-flash` |

### Ronda de ADR 0014 en Linux (Xvfb + openbox + xcompmgr, X11; IA local simulada que llama herramientas como Gemini)

| Prueba | Resultado |
|---|---|
| Respuesta con formato | ✅ negritas, `código`, enlace, lista y bloque de código con "Copy"; barra Copiar / Repetir |
| "abre writer" | ✅ Tarjeta "Open LibreOffice Writer — Needs your permission"; al permitir, Writer se abre y la tarjeta queda "Done"; la IA recibe `{"ok":true,"opened":"LibreOffice Writer"}` en un mensaje `tool` |
| "busca mis facturas" | ✅ Tarjeta que avisa "The names and folders it finds will be sent to Ollama"; 3 resultados (carpeta, PDF y TXT) con carpeta, tamaño y fecha |
| "lee la factura" | ✅ La IA pide `read_file` con la ruta encontrada; el contenido va tras el resultado |
| `open_file` de `/etc/passwd` (nunca encontrado) | ✅ Rechazado sin preguntar: "Only files a search found, or that you attached, can be opened." |
| Arrastrar 3 archivos (PNG, PDF, ZIP) desde otra ventana | ✅ Antes de soltar: miniatura de la imagen, icono del PDF, el ZIP en rojo, "Drop to add 2 files" y "fotos.zip can't be added: a format that can't be read." Al soltar: dos fichas (miniatura y tamaño) y el aviso del ZIP |
| Modelo sin herramientas (400 "does not support tools") | ✅ Se pregunta otra vez sin herramientas; "This model can't do things on your PC" bajo la respuesta |
| Reiniciar ASTRA | ✅ Las tarjetas vuelven con la conversación |
| ↑ con el campo vacío / editar y enviar | ✅ "Editing your last question"; la pregunta cambia y se responde otra vez |
| Repetir | ✅ La respuesta se escribe de nuevo |
| Ajustes › IA y Avisos (navegador) | ✅ "Actions on your PC" con Ask / Always / Never por tipo y "Ask again"; "What makes a sound" con ▶ y su interruptor |

### Windows 11 (PC de escritorio, dos monitores, No molestar de Windows activo)

| Prueba | Resultado |
|---|---|
| `check.cmd` en el PC: tsc, 95 tests de UI, fmt, clippy, tests de Rust, build de release | ✅ |
| Relé nuevo (pipe con `SECURITY_IDENTIFICATION`, ancestros con hora de inicio, stdin con plazo) con `sim-claude.cmd` | ✅ Eventos sin respuesta en 8–14 ms |
| Pregunta de Claude: "Otra respuesta" escrita en la gota y Intro | ✅ `answers: {"…": "bun (prueba QA)"}`; el teclado vuelve a la app anterior |
| Pregunta con opción | ✅ `answers: {"…": "npm"}` |
| Permiso: una "y" antes de hacer clic en la tarjeta | ✅ No llega a ASTRA (la tecla va a la ventana de delante) |
| Permiso: clic en la tarjeta y "y" | ✅ `allow`; botones con atajos "Denegar N / Permitir Y" |
| Permiso: Denegar | ✅ `deny` |
| Con el No molestar de Windows, la petición espera en la gota sin abrirse | ✅ |
| Diff en vivo: botón "+2 −1" en el paso "Edita main.tsx" (defecto 44) | ✅ Aparece (antes nunca) |
| "Abrir terminal" (defecto 52) | ❌ → ✅ Traía al frente el Explorador; tras corregirlo trae la ventana de Windows Terminal de la sesión (`terminal brought forward (its console window)`) |
| Paleta (Alt+Mayús+Espacio, porque otra app tiene Ctrl+Alt+Espacio) | ✅ Toma el teclado; buscar y ejecutar con Intro |
| No molestar desde la paleta (la gota solo puede cambiar ese campo, defecto 25) | ✅ `general.json` cambia y vuelve |
| Elegir IA desde el chat (el otro campo permitido a la gota) | ✅ |
| Paleta encima del chat: lo tecleado va a la paleta (defecto 43) | ✅ |
| Ajustes: carga asíncrona, página IA, "Cargar modelos" de LM Studio sin servidor | ✅ "¿Está abierto?" |
| Chat con LM Studio sin modelo (defecto 53) | ❌ → ✅ "Elige un modelo para esta IA en Ajustes." (sin pasar a Claude sin clave) |
| "Nueva conversación" desde la paleta (defecto 55) | ✅ Se escribe directamente en el campo, sin clic |
| Buscar "ajustes" en la paleta (defecto 54) | ✅ "Abrir Ajustes" primero |
| Registro tras las correcciones | ✅ Sin errores de la UI (el aviso de `ResizeObserver` desapareció) |
| Ajustes del usuario | Restaurados al terminar (copia previa de `config\`); ASTRA queda abierto como estaba |
| Escape en la paleta | No se puede probar así: la herramienta de control remoto no entrega la tecla Escape a ninguna app (comprobado también con el menú Archivo del Bloc de notas). Ese código no cambió en esta revisión |

### Linux (Xvfb + openbox, X11) con dos IAs locales simuladas

| Prueba | Resultado |
|---|---|
| Gota: se asoma y se abre con un clic en el borde | ✅ |
| Chat con LM Studio (URL guardada con `/v1`) que responde 429 | ✅ Petición a `/v1/chat/completions` (sin `/v1/v1`), código `rateLimited` |
| Respaldo a Ollama con un stream cortado a mitad de "ó" y de "😀" y sin `[DONE]` ni línea final | ✅ "Hola desde Ollama: canción ñandú 😀." completo; "LM Studio (límite de uso) no pudo; respondió Ollama · ollama-model-b" |
| Las dos fallan | ✅ "LM Studio (límite de uso) no pudo; Ollama tampoco" y "El servidor local no responde. ¿Está abierto Ollama o LM Studio?" |
| Solo se intentan las IAs que pueden responder | ✅ `providers=2` (las de la nube sin clave no se intentan) |

### Ronda de ADR 0010 en Linux (Xvfb + openbox + xcompmgr, X11)

| Prueba | Resultado |
|---|---|
| Separación del borde (3 px): la gota flota con la parte de arriba redonda; el panel abierto, con las esquinas de arriba redondeadas | ✅ (tras el defecto 61) |
| Páginas del panel: ocultar "Hora" y subir "Chat" en Ajustes › Gota | ✅ `general.json` cambia; la gota abre en el chat con dos páginas |
| Mirar la pantalla: captura sin ASTRA, 1568×882 px, vista previa en el campo | ✅ (la página se oculta un instante en X11) |
| Enviar con la captura | ✅ La IA recibe `image_url`; el PNG se borra al enviarse |
| Quitar una captura del campo | ✅ Se borra el archivo |
| Adjuntar con el clip (diálogo GTK "Adjuntar al chat") y preguntar en un turno posterior | ✅ El texto del archivo va en ese mensaje |
| Salir de ASTRA y volver a abrirlo | ✅ "chat restored lines=2": la conversación sigue |
| Borrar tras 2 min sin uso | ✅ "chat forgotten after its time without use"; `chat.json` borrado; lo adjuntado y no enviado se queda |
| `chat.json` y capturas solo para el usuario | ✅ 0600 / 0700 |
| Ajustes › Actualizaciones sin servidor | ✅ Lo dice y no se conecta a nada |
| Actualizaciones con un servidor HTTPS local y una clave de prueba desechable (borradas al terminar, igual que la CA de prueba) | ✅ Encuentra 0.2.0; con una firma que no corresponde: "La descarga no lleva una firma válida de ASTRA: no se ha instalado" y el archivo no cambia; con la buena: se descarga, se verifica, se sustituye la AppImage y ASTRA se reinicia |
| Buscar al iniciar | ✅ A los 45 s, aviso "Actualización disponible" en la gota con "Ver" (abre Ajustes › Actualizaciones tras el defecto 59) |

### Ronda de ADR 0010 en Windows 11 (el PC del usuario; ajustes guardados antes y restaurados después)

| Prueba | Resultado |
|---|---|
| `check.cmd` con Rust 1.99 | ❌ → ✅ Clippy nuevo (`chunks_exact_to_as_chunks`); se usa `as_chunks` |
| Mirar la pantalla | ✅ `screen captured width=2560 height=1440 excluded=true`: la gota no sale en la captura (`WDA_EXCLUDEFROMCAPTURE`) y vuelve a verse al momento |
| Clip → diálogo Abrir "Adjuntar al chat" (encima de todo) → elegir un archivo | ❌ → ✅ Cerraba la gota (defecto 64); ahora sigue abierta con el archivo en el campo |
| Pregunta con captura + README.md a LM Studio sin servidor | ✅ "El servidor local no responde…"; la captura se borra al enviarse; `chat.json` guardado |
| Cerrar ASTRA (`check.cmd`) y volver a abrirlo | ✅ La conversación sigue en la gota |
| Ajustes › Gota, IA ("Borrar el chat tras: 30 min") y Actualizaciones (sin servidor) | ✅ (Mica en Windows) |
| Notch con la hora | ✅ Reloj y "19:28" en el notch cerrado |
| "Nueva conversación" desde la paleta | ✅ Borra `chat.json` y las capturas |

### Ronda de ADR 0011 en Linux (Xvfb + openbox + xcompmgr, X11)

| Prueba | Resultado |
|---|---|
| Puntero subiendo de 62 a 2 px del borde | ✅ La gota sale, se alarga hacia el puntero hasta media zona y se recoge en una gotita junto al borde; encima, apenas más grande |
| Clic derecho en el panel | ✅ Sin menú |
| Todas las páginas de Ajustes en claro y oscuro (servidor de Vite + Chromium) | ✅ Secciones, sin páginas vacías, desplegables legibles |

### Ronda de ADR 0011 en Windows 11 (el PC del usuario; ajustes guardados antes y restaurados después)

| Prueba | Resultado |
|---|---|
| `check.cmd` (f2fe0e6) | ✅ |
| Clic derecho en la gota abierta | ✅ Sin "Guardar como" ni "Imprimir" |
| Ajustes en "Claro" sobre Windows oscuro | ✅ Mica y la barra de título claras, como la página; vuelta a "Oscuro" |
| Desplegable Ajustes › IA › Modelo | ✅ Legible en claro y en oscuro |
| Barra lateral | ✅ General, Funciones · La gota · Herramientas · Tu PC; Batería no sale en el PC de escritorio |
| Rueda dentada del reloj en la gota | ✅ Abre Ajustes. Un primer intento con el control remoto se registró como pulsación fuera del panel y lo cerró; con el panel abierto en la hora y el puntero encima no se repitió |
| Ajustes del usuario al terminar | ✅ Iguales a la copia previa |

### Ronda de ADR 0012 en Linux (Xvfb + openbox + xcompmgr, X11)

| Prueba | Resultado |
|---|---|
| Clic a 12 px del borde (zona Normal, 14 px) / a 20 px | ✅ Abre la gota / el clic pasa a la ventana de debajo |
| Arrastrar la barra de un reproductor MPRIS simulado (con `mpris:trackid` y `CanSeek`) | ✅ `SetPosition /org/mpris/MediaPlayer2/track/7 150000000`; la barra salta a 2:30 y sigue con la señal `Seeked` |
| "Crear clave" de Claude (navegador simulado) | ✅ Abre `https://platform.claude.com/settings/keys`; en Linux pide pegarla (sin portapapeles) |
| "Iniciar sesión con OpenRouter" | ✅ URL con reto S256 y `state`; un callback con otro `state` o a otra ruta → 404 y sigue esperando; "Cancelar" cierra el puerto; código falso → la pestaña dice que no se entregó la clave (tras el defecto 74) y Ajustes también; rechazo → "No se ha conectado nada" |

### Ronda de ADR 0012 en Windows 11 (el PC del usuario; ajustes guardados antes y comparados después)

| Prueba | Resultado |
|---|---|
| `check.cmd` (dd39bf0) | ✅ 117 tests de UI, tests de Rust, clippy, build |
| Icono de la bandeja | ✅ El cuadrado índigo con la estrella se ve en la barra oscura |
| Notch abierto en la hora → rueda abajo → notificaciones (2) → rueda abajo sobre la lista | ✅ Pasa a Música; rueda arriba vuelve hasta la hora |
| Spotify en pausa: arrastrar la barra de 0:00 a 1:03, reproducir 2 s, pausar | ✅ Suena desde 1:03 (Spotify buscó de verdad); al pausar el ecualizador se recoge suave; se devolvió a 0:00 y en pausa |
| Zona de clic Normal (pantalla al 100 %): clic a ~12 px / ~21 px del borde | ✅ Abre / no abre |
| Ajustes › IA e Integraciones | ✅ Sin variables de entorno, GitHub CLI ni IAs locales en este PC: no sale "En este PC" |
| Ajustes del usuario al terminar | ✅ Iguales a la copia previa, más `grabDepth: 14` (el valor por defecto nuevo) |
| No probado en este PC | El fundido de portadas al cambiar de canción (habría cambiado la canción de Jose) y guardar una clave copiada (habría escrito en su almacén de credenciales); probados en el navegador y en Linux |

### Ronda de ADR 0013 en Windows 11 (el PC del usuario)

| Prueba | Resultado |
|---|---|
| `check.cmd` (5e0bc63 y 40c2fac) | ✅ |
| Chat: "Hola, ¿me oyes?" con Claude (activa), OpenAI y Gemini | ✅ Claude y OpenAI sin créditos de API (lo dice cada una); Gemini cambió solo a `gemini-3.8-flash` (sugerido por su propio error), lo guardó y respondió |
| GitHub con la cuenta de Jose | ✅ Ficha "Sin pull requests abiertas · 85 contribuciones este año"; página con el calendario y la CI de sus repos |
| Errores de GraphQL | Encontrado: "Resource not accessible by personal access token" en `defaultBranchRef` de algunos repos: el token de grano fino necesita **Contents: read** para leer la rama principal. La plantilla de "Crear clave" lo pide ahora; a un token ya creado se le añade en GitHub (Settings › Developer settings › Fine-grained tokens › Edit) |
