# ADR 0014 — Un chat que actúa en tu PC (con permiso), con formato, y archivos que se ven antes de soltarlos

- Estado: aceptada (6 oct 2026).
- Contexto: Jose quiere decirle al chat "ábreme X aplicación", "búscame X en mi ordenador" o "abre X y el apartado Y", que pueda hacer cosas en el PC si le da permiso; que arrastrar archivos al chat se vea mejor; que el chat esté "súper completo" y "más currado"; y que los sonidos estén bien integrados.
- Decisiones de Jose: acciones **abrir apps y apartados**, **buscar y abrir archivos** y **controlar el PC** (sin ejecutar comandos); permiso con **tarjeta: Permitir · Siempre · No**; apartados con **enlaces directos** (sin clics automáticos); además, **arrastrar más bonito**, **respuestas con formato**, **copiar, repetir y editar** y **sonidos del chat**.

## Herramientas de la IA

Las IAs piden acciones con su propio mecanismo de herramientas, según la documentación de cada una:

| Proveedor | Cómo |
|---|---|
| Claude | `tools` con `input_schema`; la respuesta trae bloques `tool_use` (la entrada llega en trozos `input_json_delta`) y se contesta con `tool_result`. Se puede mezclar con la búsqueda web: los bloques del servidor se devuelven tal cual dentro del turno. |
| OpenAI, Gemini, OpenRouter, Ollama, LM Studio | `tools` de Chat Completions; `delta.tool_calls` por trozos (por `index`), `finish_reason: tool_calls`; resultado en mensajes `tool`. |
| Gemini 3 | Además, **firma de pensamiento** en `tool_calls[].extra_content.google.thought_signature`, que hay que devolver con la llamada (si falta: 400). ASTRA la guarda con la llamada y la devuelve; a las llamadas sin firma (de otra IA o de antes) les pone el valor que Google documenta para eso (`skip_thought_signature_validator`), solo en la primera de cada paso. |
| Un modelo sin herramientas | OpenRouter ("No endpoints found that support tool use"), Ollama ("… does not support tools"): se pregunta otra vez sin herramientas, se recuerda para ese modelo y el chat lo dice ("Este modelo no puede hacer acciones"). |

- La conversación guarda el turno entero (llamadas y resultados) en el formato de Claude y se convierte para cada proveedor. Las ids que Claude no acepta se adaptan (igual en la llamada y su resultado); la búsqueda web de turnos ya terminados se quita al guardar (es grande y solo la necesitaba ese turno).
- Como mucho 6 rondas y 12 acciones por respuesta; pasado el límite, la IA recibe "no más acciones, di qué hiciste" y, si insiste, el turno se cierra.
- Después de la primera acción ya no se pasa a otra IA si algo falla: la respuesta no empieza de cero en otra.
- Las herramientas usan solo `type`, `properties`, `required`, `description` y `enum` del JSON Schema: lo que aceptan todos (Gemini incluido).

## Acciones (las 11)

| Acción | Windows | Linux | Qué recibe la IA |
|---|---|---|---|
| Abrir una app | La lista de Inicio (carpeta de shell `FOLDERID_AppsFolder`, apps de la Store incluidas) y `shell:AppsFolder\<id>` | Menú de aplicaciones (`AppInfo` de GIO) | Qué app se abrió; si hay varias parecidas, sus nombres para preguntarte |
| Página de Configuración | `ms-settings:<página>` (ids `[a-z0-9-]`) | — | — |
| Abrir enlace | `ShellExecuteW` | `xdg-open` | Solo `https` y enlaces de apps conocidas: `spotify:`, `steam://`, `discord://`, `ms-windows-store:`, `mailto:`, `msteams:`, `whatsapp:`, `slack://`, `tg://`, `zoommtg://` |
| Buscar archivos | Recorrido propio | Igual | Nombre, ruta, tamaño y fecha de lo encontrado |
| Abrir / mostrar en carpeta | `ShellExecuteW` / `SHOpenFolderAndSelectItems` | `xdg-open` / `FileManager1.ShowItems` (D-Bus) | — |
| Leer un archivo | Igual que adjuntarlo (texto, imágenes; PDF solo Claude) | Igual | Su contenido |
| Música | Las sesiones de medios de siempre | MPRIS | Qué suena |
| Volumen | Core Audio (`IAudioEndpointVolume`) | `wpctl` o `pactl` si están | El volumen después |
| No molestar | El de ASTRA | Igual | — |
| Captura | Solo donde el sistema deja fuera a ASTRA (`WDA_EXCLUDEFROMCAPTURE`) | — (la página tendría que esconderse) | La imagen |
| Portapapeles | Con la ventana de ASTRA como dueña | `wl-copy`, `xclip` o `xsel` si están | — |

**Buscar**: recorre Escritorio, Documentos, Descargas, Imágenes, Música y Vídeos (si el sistema no los nombra, los de siempre en la carpeta personal; nunca la carpeta personal entera) en anchura, sin seguir enlaces, sin ocultos ni carpetas de otros programas (`node_modules`, `target` junto a un `Cargo.toml`, `AppData`…), como mucho 2,5 s. Todas las palabras deben estar en el nombre, sin importar tildes ni mayúsculas; primero lo que más se parece y lo más reciente. No usa el índice de Windows: en el PC de Jose (AtlasOS) el servicio está activo pero no tiene su carpeta personal (comprobado: 0 resultados para "astra" con la carpeta `Astra` en el escritorio).

## Permiso

- Cada acción es una tarjeta en el chat, donde iba la respuesta: qué va a hacer (con el icono de la app), qué se enviará a qué IA si comparte algo (los nombres que encuentra una búsqueda, un archivo, una captura) y **Permitir · Siempre · No**. Espera 5 minutos; sin respuesta es un no. Si la gota está cerrada, se abre en el chat (salvo con No molestar) y suena.
- "Siempre" vale para ese tipo de acción y lo guarda **Rust** al contestar una tarjeta de verdad (la gota no puede cambiar esos ajustes por su cuenta). Ajustes › IA › Acciones en tu PC enseña cada tipo con Preguntar / Siempre / Nunca, y "Nunca" no se le ofrece a la IA.
- **Archivos**: solo se abren o leen los que encontró una búsqueda de esta conversación o los que el usuario dio al chat (la IA no puede inventarse una ruta); los programas, scripts y accesos directos nunca se abren como archivos (las apps, por "abrir app", con su nombre en la tarjeta). Pulsar un resultado lo abre (el clic es el permiso).
- Lo comprobado antes de preguntar no pregunta: una app que no existe, una ruta que nadie encontró o un PDF para una IA que no lo lee fallan en la tarjeta directamente.

## El chat

- **Formato**: negritas, cursivas, listas, citas, código (con "Copiar") y enlaces, con un analizador propio que da datos y no HTML: nada de lo que escriba la IA puede ejecutarse en la página. Los enlaces solo se abren si son `https`/`mailto` y al pulsarlos. Los bloques que no cambian con cada palabra conservan sus elementos (sin parpadeo).
- **Copiar** una respuesta o un bloque, **Repetir** (o "Otra IA": la misma pregunta empezando por otra), **Editar** la última pregunta (lápiz o ↑ con el campo vacío; sus archivos se quedan).
- **Arrastrar**: al entrar en la gota, Rust describe lo que llega (tipo, tamaño, miniatura de las imágenes con el caché de miniaturas de Windows o GdkPixbuf) y avisa de lo que no podrá ir (carpetas, formatos que no se leen, demasiado grande) antes de soltar. En el campo, cada archivo con su miniatura o icono y su tamaño; lo que no vale sale con su motivo. En la conversación, las imágenes enviadas se ven en pequeño.

## Sonidos

- Nuevos: respuesta lista (si no estabas mirando el chat), acción hecha, archivos que llegan; el permiso de una acción usa el de "te necesita".
- Ajustes › Avisos y silencio › **Qué suena**: cada cosa que suena con ▶ para escucharla y su interruptor (`general.mutedSounds`).
- Callan con el No molestar de ASTRA, el silencio de Windows (si se sigue) y, nuevo, con un juego o vídeo a pantalla completa delante y el modo juego activo (`sounds_quiet`).

## Seguridad

- Ninguna acción sin tarjeta (o sin el "Siempre" que eligió el usuario para ese tipo); ningún comando; ningún esquema de enlace fuera de la lista (ni `file:`, `ms-msdt:`, `search-ms:`…).
- La gota solo puede contestar tarjetas que existen, abrir lo encontrado y copiar texto; no puede marcar "Siempre" sin una tarjeta.
- Lo que una acción envía a la IA lo dice su tarjeta antes de permitirla.
