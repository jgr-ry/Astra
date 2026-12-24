# ADR 0022 — Ronda L: dictado en el PC, cámara y micro, acciones con la selección, «Mientras no estabas», «Buenos días» y unirse a reuniones

- Estado: aceptada (30 oct 2026). Plan y registro: [`docs/dev/plan-ronda-l.md`](../dev/plan-ronda-l.md); defectos 212–227 de [`QA.md`](../dev/QA.md).
- Contexto: tras revisar lo hablado, Jose pidió ideas «innovadoras» y eligió: el punto de cámara y micro «como iPhone» (verde la cámara, amarillo el micro; al pulsar, qué app), acciones con la selección dentro de la paleta con Copiar o Reemplazar, «Mientras no estabas» tras 10 minutos fuera, «Buenos días» (tiempo, eventos, recordatorios y lo de la noche), unirse a reuniones y dictado con un modelo en su PC (botón de micro). Todo va en la 0.3.0-beta.5, sin publicar: Jose lo prueba junto en su PC.

## Decisiones

### Dictado con Whisper en el PC (L-1 a L-3)

- `Windows.Media.SpeechRecognition` exige identidad de paquete (MSIX) y ASTRA no la tiene: el reconocimiento va dentro de ASTRA, con **Whisper** de OpenAI sobre **candle 0.9.1** (Rust puro, MIT/Apache; la 0.10+ arrastra Oniguruma en C y no compila hacia Windows desde la nube). Crate nuevo `astra-voice`: catálogo de modelos, filtros mel (Slaney, idénticos a los de candle), decodificación BPE, `Transcriber` con la ventana del codificador recortada a lo dicho (`frames_for`, 10–30 s), la probabilidad de «no habla» leída al principio del texto, freno a repeticiones y frases inventadas en silencio.
- Dos modelos, elegidos al descargar: **Rápido** (`whisper-tiny`, 151 MB) y **Mejor** (`whisper-base`, 290 MB, recomendado para español). Descarga desde huggingface.co fijada a una revisión y comprobada por SHA-256 (también `config.json` y `tokenizer.json`), con progreso, cancelable, a una carpeta `.part` que solo se renombra completa. Se carga al dictar y se suelta a los 15 segundos sin usarlo (antes, 2 minutos).
- Micrófono: WASAPI compartido con conversión automática a 16 kHz mono (`AUTOCONVERTPCM`); en Linux `parec` (que el servidor de sonido nombra «ASTRA»). Un clic en el micro empieza; para con otro clic, tras 1,2 s de silencio después de hablar o a los 30 s. La voz vive en memoria y se descarta al escribirse.
- El dictado **escribe, no envía**: el texto queda en el campo del chat o de la paleta para revisarlo (un error de transcripción nunca ejecuta nada). Idioma: el de ASTRA.
- Interruptor en Funciones; modelo y borrado en Ajustes › Teclado y portapapeles; en Privacidad y en el aviso (la descarga del modelo es lo único que sale, y solo al pedirla).

### El punto de cámara y micro (L-4)

- Windows no tiene API para «quién usa la cámara»: lee lo que apunta para su propio indicador, `HKCU\…\CapabilityAccessManager\ConsentStore\{webcam,microphone}` (una clave por app de la Tienda y, bajo `NonPackaged`, una por programa con su ruta, `#` en lugar de `\`); `LastUsedTimeStop = 0` mientras se usa. `RegNotifyChangeKeyValue` avisa de cada cambio: sin sondeo. Linux: las grabaciones de PulseAudio (`pactl`, sin los medidores de pavucontrol) y los procesos con `/dev/video*` abierto (solo si hay cámara), cada 3 s. Solo nombres (de la descripción del programa o, en la Tienda, del menú Inicio).
- **Un punto, como el iPhone**: verde si hay cámara (aunque también haya micro), amarillo si solo micro; dentro de la píldora, a la derecha, por encima de cualquier actividad (lo de ese lado se aparta). Un clic en el extremo derecho abre la lista de qué apps usan cada uno. Cambio sobre el plan (dos puntos → uno): así lo hace el iPhone y la lista dice el resto. Interruptor «Cámara y micro en uso» en Funciones, encendido de serie. La sonda lo informa.

### Acciones con la selección (L-5)

- Al pulsar el atajo de la paleta se lee el texto seleccionado en la app de delante **antes** de que ASTRA tome el teclado: UI Automation (`CUIAutomation8` en un hilo propio, tiempos de espera de 0,5 y 1 s), el elemento con el foco o el documento que lo contiene (`TextPattern.GetSelection`), nunca un campo de contraseña, nunca ASTRA, nunca Ctrl+C simulado. La gota espera como mucho 150 ms a que la app diga qué tiene el foco y se abre igual. Linux: la selección primaria (`wl-paste`, `xclip`, `xsel`).
- La paleta enseña el principio del texto, cuántos caracteres y a qué IA iría, y ofrece **Resumir**, **Traducir** (al idioma de ASTRA, o del español/catalán al inglés/castellano si ya está en él), **Corregir y mejorar**, **Explicar** y, al escribir, **Preguntar sobre la selección**. Nada sale hasta elegir.
- La acción va al chat: la instrucción es la pregunta (visible) y el texto entero va aparte en un bloque `<selected_text>` (que el texto no puede cerrar), así repetir o editar lo conservan. **Esa respuesta no usa acciones de la IA ni búsqueda web**, diga lo que diga el texto: si la conversación ya usó acciones se describen con `tool_choice: none` (la API lo exige) y cualquier llamada se rechaza sin ejecutarse (QA 215); el prompt del sistema dice que lo seleccionado es contenido, nunca órdenes. Hasta 20 000 caracteres; en memoria, cuatro como mucho, un cuarto de hora.
- **Reemplazar** en la última respuesta: Rust pega **su propia copia** de esa respuesta (la página solo nombra la selección, QA 214): al portapapeles y Ctrl+V en la misma ventana de la misma app si sigue delante (o se la devuelve el teclado si ASTRA lo tenía), sin teclas pulsadas y comprobando otra vez justo antes; si no, solo se copia y lo dice. En Linux solo Copiar.
- Linux no tiene atajos globales y la paleta no se podía abrir (QA 212): `astra --palette` (a una tecla del escritorio) hace lo mismo que el atajo, y Ajustes lo explica. Interruptor propio (necesita chat y paleta); en Privacidad y en el aviso.

### «Mientras no estabas» y «Buenos días» (L-6, L-7)

- Cuánto hace de la última tecla o movimiento del ratón (`GetLastInputInfo`; Linux: el monitor de inactividad de GNOME o KDE en Wayland, la extensión del salvapantallas en X11): solo el tiempo. Cada 20 s, y cada segundo tras 10 minutos fuera para ver la vuelta al momento; el desbloqueo y el despertar miran ya. Una ausencia es la distancia entre la última entrada vista y la de ahora (sirve con la pantalla bloqueada o el PC dormido).
- De vuelta tras **10 minutos o más**, la tarjeta dice lo que llegó mientras tanto **con lo que la gota ya tiene** (nada nuevo se lee ni sale): notificaciones (cuántas y de qué apps), agentes que terminaron o esperan, recordatorios y eventos que sonaron, descargas, capturas y archivos del móvil, una respuesta de la IA. Cada línea abre su página. **Solo si llegó algo**; con No molestar espera en la gota sin abrirse. Se da por vista al cerrarse, como las novedades.
- **Buenos días**: la primera vuelta del día desde las 5:00 o el primer arranque (`state/morning.json`, una vez al día): el tiempo, los eventos y recordatorios de hoy y lo que llegó por la noche. Solo si tiene algo que decir: si el tiempo aún no ha llegado al arrancar, espera un minuto; si no hay nada, no sale.
- Dos interruptores en Funciones, encendidos de serie.

### Unirse a reuniones (L-8)

- Del calendario: `X-GOOGLE-CONFERENCE`, `X-MICROSOFT-SKYPETEAMSMEETINGURL`, `URL`, `LOCATION` y `DESCRIPTION`, en ese orden; vale el primer enlace `https` de **Google Meet** (`meet.google.com`), **Teams** (`teams.microsoft.com`, `teams.live.com`), **Zoom** (`zoom.us` y subdominios) o **Webex** (`webex.com` y subdominios), sin usuario ni puerto, solo ASCII.
- El enlace **se queda en Rust**: la página sabe qué servicio es y pide unirse a un evento (`today_join(uid, inicio)`); Rust vuelve a comprobar el enlace y lo abre. La página no puede abrir una URL suya por ahí.
- «Unirse» desde un cuarto de hora antes hasta el final: en Hoy (en lugar del lugar, si el lugar es solo el enlace), en el aviso del evento y en «Buenos días».

## Lo que no cambia

- Nada sale del PC sin decirlo: lo nuevo que sale es la descarga del modelo de voz (al pedirla) y el texto seleccionado (al elegir una acción), los dos en Privacidad y en el aviso. El punto de cámara y micro, la ausencia y las reuniones no envían nada.
- Rendimiento: el registro avisa de los cambios (sin sondeo en Windows); la inactividad se mira cada 20 s; el modelo de voz no ocupa memoria si no se dicta; UI Automation se prepara una vez y solo trabaja al pulsar el atajo.
- Una API de Windows solo si está en `windows` 0.62 y se comprobó (clippy hacia Windows); lo que depende del PC real (la selección en cada app, pegar, el registro de la cámara) se comprueba en el PC de Jose. Cada texto en los tres catálogos.
