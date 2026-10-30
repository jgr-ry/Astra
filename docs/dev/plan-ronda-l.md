# Plan — Ronda L: dictado en el PC, cámara y micro, acciones con la selección, al volver, buenos días y reuniones

> Estado: **aprobado** (30 oct 2026). Jose, tras la revisión de lo hablado: "coméntame más ideas… algo innovador" y "hazme preguntas para las ideas". Eligió: **cámara y micro como el iPhone** (verde la cámara, **amarillo** el micro; al pulsar, qué app lo usa); **acciones con la selección** dentro de la paleta (sin preferencia de acciones: todas) con **Copiar o Reemplazar**; **«Mientras no estabas»** tras 10 min fuera; **Buenos días** con tiempo, eventos, recordatorios y lo de la noche; **Unirse a reuniones**; **dictado con un modelo en su PC** (botón de micro). Versión: "ves haciendo la siguiente versión, luego pruebo en mi PC todo junto" → todo va en la **0.3.0-beta.5** (aún sin publicar).

## Investigado (30 oct 2026)

| Pregunta | Respuesta | Fuente |
|---|---|---|
| Reconocimiento de voz de Windows | `Windows.Media.SpeechRecognition` exige identidad de paquete (MSIX): una app sin empaquetar como ASTRA no puede usarlo | Microsoft Learn, «Speech recognition» |
| Modelo en el PC | Whisper de OpenAI con **candle 0.9.1** (Rust puro, MIT/Apache; la 0.10+ arrastra `tokenizers` con Oniguruma en C, que no compila hacia Windows desde la nube). Prototipo en la nube (2 núcleos): tiny 151 MB, ~1,7 s; base 290 MB, ~1 s con la ventana del codificador recortada a 10 s (1000 tramas) y la misma calidad en frases cortas; filtros mel calculados (Slaney) idénticos a los de candle (diferencia máx. 1,9e-9). Binario +~3,5 MB | prototipo `scratchpad/wproto` |
| Origen del modelo | `huggingface.co/openai/whisper-tiny` @169d4a43 (model.safetensors 151 061 672 B, SHA-256 7ebd0e69…2395) y `openai/whisper-base` @e37978b9 (290 403 936 B, 07cadb9f…807b); `config.json` y `tokenizer.json` con su SHA-256; descarga fijada a la revisión y comprobada | `curl -I` (X-Linked-Size/ETag) |
| Cámara y micro en uso | Sin API oficial. Windows lo apunta en `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{webcam,microphone}\…` (`LastUsedTimeStop = 0` mientras se usa; apps de escritorio bajo `NonPackaged\C:#ruta#app.exe`); `RegNotifyChangeKeyValue` avisa del cambio sin sondeo. Se comprueba en el PC (sonda) antes de enseñarlo | velociraptor (artefacto CapabilityAccessManager), script de referencia; Microsoft Learn (RegNotifyChangeKeyValue) |
| Texto seleccionado | UI Automation: elemento con foco → `TextPattern` → `GetSelection` → `GetText` (navegadores, Word, Bloc de notas; no todas las apps). Nunca Ctrl+C simulado (en un terminal sería interrumpir). Linux X11: la selección PRIMARY | Microsoft Learn (IUIAutomationTextPattern::GetSelection) |
| Ausencia | `GetLastInputInfo` (sesión entera; también el desbloqueo) | Microsoft Learn |

## Fases (riesgo primero)

| # | Fase | Verificación |
|---|---|---|
| 1 | **Dictado**: crate `astra-voice` (catálogo de modelos, mel, decodificación BPE, `Transcriber` con candle); captura del micro (`astra-platform::mic`: WASAPI compartido con conversión a 16 kHz mono; Linux `parec`); servicio y comandos (`dictation_*`, descarga con huella y progreso, modelo que se suelta tras 2 min); micro en el chat y la paleta; Ajustes (modelo, borrar), Funciones, Privacidad y aviso | tests (mel, BPE, ventana, catálogo); prueba con el modelo de verdad (es); Linux en vivo con PulseAudio y una fuente de prueba; clippy Windows |
| 2 | **Cámara y micro**: `astra-platform::inuse` (ConsentStore + aviso del registro; Linux `pactl` + `/proc`), evento, punto verde/amarillo en la isla y el notch, al pulsarlo la vista de qué apps; sonda | tests del análisis de claves; capturas; sonda en el PC |
| 3 | **Acciones con la selección**: lectura al pulsar el atajo de la paleta (UIA / PRIMARY), filas Resumir, Traducir, Corregir y mejorar, Explicar, Preguntar…; resultado con Copiar y Reemplazar (pegar en la ventana de antes) | tests de los textos de acción; Linux en vivo con PRIMARY |
| 4 | **Al volver y Buenos días**: ausencia ≥ 10 min → `astra://back`; tarjeta con lo llegado desde entonces (solo si hay algo); por la mañana (primera vuelta del día desde las 5:00) con tiempo, eventos, recordatorios | tests de la regla de mañana; capturas |
| 5 | **Unirse a reuniones**: enlace de Meet, Teams, Zoom o Webex en el evento (URL, LOCATION, DESCRIPTION, X-GOOGLE-CONFERENCE); «Unirse» en el aviso, en Hoy y en Buenos días; abre solo enlaces de esos servicios | tests del lector de enlaces |
| 6 | **Revisión y versión**: revisión independiente, QA, ADR 0022, novedades es/en/ca de la beta.5 ampliadas, M2, estado; PC: sync, check, probe (cámara/micro, Bluetooth), perf | `check.log` RESULT OK; `probe.log` |

## Decisiones

| # | Decisión | Elegido | Por qué |
|---|---|---|---|
| L-1 | Motor del dictado | Whisper en el PC con candle 0.9.1; el usuario elige al descargar **Rápido** (tiny, 151 MB) o **Mejor** (base, 290 MB, recomendado para español); idioma = el de ASTRA (es/en/ca) | Jose eligió «modelo en tu PC»; base reconoce bastante mejor y, con la ventana recortada, tarda lo mismo |
| L-2 | El dictado escribe, no envía | El texto queda en el campo para revisarlo; Intro como siempre | Un error de transcripción nunca ejecuta nada |
| L-3 | Grabar | Clic en el micro; para con otro clic, tras 1,2 s de silencio después de hablar o a los 30 s; la voz vive en memoria y se descarta | Sin teclas de mantener (sin ganchos de teclado) |
| L-4 | Cámara y micro | Punto a la derecha de la píldora (isla y notch), dentro de ella y sobre cualquier actividad (lo de ese lado se aparta); **un solo punto como en el iPhone**: verde si hay cámara (aunque también haya micro), amarillo si solo micro; clic en el extremo derecho → vista con qué apps usan cada uno; interruptor en Ajustes › Funciones «Cámara y micro», encendido de serie (en vez de un elemento del notch: es un indicador de privacidad y no compite por el sitio) | Como el iPhone; lo pidió Jose. Cambio sobre el plan (dos puntos → uno): así lo hace el iPhone y la vista dice el resto |
| L-5 | Acciones con la selección | Se lee la selección al pulsar el atajo de la paleta, antes de que ASTRA tome el foco (la gota espera como mucho 150 ms a que la app de delante diga qué tiene el foco); la paleta enseña el principio del texto, cuántos caracteres y a qué IA iría; la acción va al chat (la instrucción como pregunta, el texto entero aparte; se puede repetir o editar), **sin acciones de la IA ni búsqueda web** en esa respuesta; «Reemplazar» en la última respuesta pega con Ctrl+V en la ventana de antes si sigue delante (o la trae, si ASTRA tenía el teclado) y si no, solo copia; en Linux solo Copiar. Interruptor propio en Funciones (necesita chat y paleta). Linux no tiene atajos globales: `astra --palette` (atajo del escritorio) hace lo mismo que el atajo | Elegido por Jose; nada sale sin pulsar una acción; el texto no puede mandar a la IA hacer cosas |
| L-6 | Al volver | 10 min sin entrada (o bloqueo) y vuelta; la tarjeta solo si llegó algo, contado con lo que la gota ya tiene (notificaciones, agentes, avisos, archivos, una respuesta del chat); sin IA; con No molestar espera en la gota sin abrirse; interruptor propio en Funciones | Elegido; local |
| L-7 | Buenos días | La primera vuelta del día a partir de las 5:00 (o el primer arranque): tiempo, eventos de hoy (con Unirse), recordatorios de hoy y lo de la noche; una vez al día (`state/morning.json`); solo si tiene algo que decir (espera un minuto a que llegue el tiempo al arrancar); interruptor propio | Elegido; una tarjeta vacía cada mañana sería ruido |
| L-8 | Reuniones | Solo `https` de meet.google.com, teams.microsoft.com, teams.live.com, zoom.us (y subdominios) y webex.com (y subdominios), sin usuario ni puerto; de `X-GOOGLE-CONFERENCE`, `X-MICROSOFT-SKYPETEAMSMEETINGURL`, `URL`, `LOCATION` y `DESCRIPTION`; el enlace lo guarda Rust (nunca va a la página) y la página pide abrir el de un evento; «Unirse» desde 15 min antes hasta el final | La página no abre enlaces arbitrarios |
| L-9 | Aviso y Privacidad | `CONSENT_VERSION` sigue en 2 (la beta.5 no está publicada): el texto añade la descarga del modelo de voz (huggingface.co, solo al pedirla) y lo de la selección | Quien venga de la beta.4 lo verá una vez con todo |

## Siempre / Nunca

- Siempre: cada texto en es, en y ca; lo que sale del PC, en Privacidad y en el aviso; descargas fijadas a una revisión y comprobadas por SHA-256; el modelo se carga solo al dictar y se suelta después; capturas por el chat.
- Nunca: grabar sin el clic del usuario; guardar la voz; Ctrl+C simulado; abrir enlaces que no sean de reuniones conocidas; leer la selección sin que el usuario pulse el atajo.

## Progreso

| Fase | Estado | Commit |
|---|---|---|
| 1 Dictado | hecho (Linux en vivo: dictado con el modelo de verdad, sin micro → `noMic`; clippy Windows) | 644c6c5 |
| 2 Cámara y micro | hecho (Linux en vivo con una grabación falsa; capturas; sonda en el PC: el registro se lee — 6 apps de cámara y 48 de micro —, nada en uso al probar) | 644c6c5, 8ad8cf6 |
| 3 Acciones con la selección | hecho (Linux en vivo con PRIMARY y `--palette`; clippy Windows; UIA y Reemplazar, en la prueba de Jose) | 50edb26 |
| 4 Al volver y Buenos días | hecho (Linux en vivo: Buenos días al arrancar con un recordatorio; ausencia de 11 min con una captura) | e6f4002 |
| 5 Unirse a reuniones | hecho (tests del lector de enlaces; capturas) | e6f4002 |
| 6 Revisión y versión | revisión independiente (Rust y UI) hecha y corregida (QA 214–227); ADR 0022, QA, M2, README y novedades es/en/ca; PC: `sync.cmd` y `check.cmd` RESULT OK (22a9354 y 8ad8cf6), sonda; falta la prueba de Jose y publicar | 351f386, 22a9354, 8ad8cf6, (este commit) |

## Registro de ejecución (30 oct 2026)

- **Desviaciones del plan**: un solo punto en vez de dos (L-4: verde si hay cámara, amarillo si solo micro; la lista dice el resto), como el iPhone. Linux no podía abrir la paleta (sin atajos globales): `astra --palette` hace lo mismo que el atajo (QA 212). «Reemplazar» no pega lo que diga la página: Rust pega su propia copia de la última respuesta sobre esa selección (QA 214). La respuesta sobre la selección describe las acciones ya usadas con `tool_choice: none` porque la API de Anthropic rechaza una historia con `tool_use` sin herramientas (QA 215). En Wayland la inactividad sale solo de GNOME o KDE (XWayland no ve la entrada de las apps nativas, QA 220).
- **Verificación en la nube**: `cargo fmt`, `clippy` (Linux y Windows 1.99) limpios; `cargo test --workspace` 319 (app 33, core 242, plataforma 25, voz 8 + 1 ignorado, relé y resto); `tsc`, vitest 173; Linux en vivo con capturas enviadas a Jose (QA.md › Ronda de ADR 0022 en Linux).
- **Verificación en el PC de Jose** (Windows 11, AtlasOS): `sync.cmd` OK (872408b..22a9354 subido a GitHub); `check.cmd` sobre 22a9354 **RESULT: OK** (npm ci, tsc, 173 tests de UI, fmt, clippy, 301 tests de Rust en Windows, `tauri build` 193 s). Sonda: batería Bluetooth ninguna (5 ms; ningún dispositivo suyo la da a Windows), cámara y micro sin apps en uso (0 ms), notificaciones (WhatsApp, Claude), OCR y TLS del móvil como antes. La sonda dice ahora también cuántas apps tiene el registro de Windows para cada uno (así «nada en uso» es una lectura y no un fallo) y cuánto hace de la última entrada (8ad8cf6, `check.cmd` RESULT OK otra vez, `tauri build` 145 s): **6 apps de cámara y 48 de micro en el registro**, ninguna en uso; `GetLastInputInfo` 344 ms tras el doble clic que la lanzó. Lo que solo se ve con apps y manos de verdad (la selección en cada app, Reemplazar, el punto con una llamada, el dictado con su micro) queda para la prueba de Jose.
- **Encontrado en la prueba de Jose** (31 oct): con el tema oscuro el aviso no se podía aceptar (el recuadro no se desplazaba y la casilla quedaba fuera): un prefijo del tema claro que dejó una edición de la ronda J en `.setup-scroll` (QA 228, también en la beta.4 publicada, para instalaciones nuevas); y a 760 px las formas del setup iban una por fila y tapaban los botones (QA 229). Arreglados con un test que falla sin el arreglo (`themes.test.ts`) y `tools/dev/setup-audit.cjs`, que recorre el setup entero a 4 tamaños y en los 2 temas.
- **Fuera de esta ronda**: dictado con tecla mantenida, acciones propias en la paleta, idiomas de traducción a elegir (no elegidos); atajos globales en Linux; Reemplazar en Linux.
