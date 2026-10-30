# ADR 0021 — Ronda K: la gota negra, Hoy como Tiempo, letras, la isla partida, la nota, los recordatorios y el recorte

- Estado: aceptada (30 oct 2026). Plan y registro: [`docs/dev/plan-ronda-k.md`](../dev/plan-ronda-k.md); defectos 194–211 de [`QA.md`](../dev/QA.md).
- Contexto: con la beta.4 lista, Jose pidió más funciones, mejores animaciones, una gota mejor, el tiempo «como la app del iPhone», letras sincronizadas «como Spotify», arreglar fallos y capturas por el chat. Eligió letras (de serie), la línea en la isla o el notch cerrados, la isla partida, la nota rápida, recordatorios con texto, una captura nueva desde Archivos y la batería Bluetooth; Hoy con cielo, por horas, 10 días y fichas. A mitad de ronda corrigió la gota: «la quiero negra totalmente… cuando me referí a la gota era el estilo».

## Decisiones

### La gota: negro total, lo líquido en el movimiento (K-13)

- No es un dibujo de gota: una perla negra y mate que cuelga del borde (separación 0: menisco pequeño, sin cuello, fondo redondo) o un canto rodado que flota (con separación). Una silueta por `shapePath` (`closedDrop`).
- Sin brillo ni destello en la gota, el notch y la isla, y sin el filo claro: negro total. Un filo fino solo con «Aumentar el contraste»; el tono blanco conserva su borde.
- Lo líquido es el movimiento: muelles, se estira al salir y se aplasta al volver, se inclina tras el puntero, el filtro *goo* (`feGaussianBlur` + `feColorMatrix`) la une al borde solo mientras sale o entra (nunca en reposo), una gotita al irse y una onda al pulsar.

### Hoy como la app Tiempo (K-4)

- Open-Meteo con `hourly`, `daily` (10 días) y `current` ampliados (`timezone=auto`); `Weather` crece de forma compatible. El cielo se pinta dentro del panel según el tiempo y la hora (la gota sigue negra o blanca); por horas, 10 días con barras de temperatura y fichas (UV, viento, humedad, sensación, amanecer/anochecer, precipitación). Sin calidad del aire. La animación del cielo solo corre con el panel abierto.

### Letras sincronizadas (K-5, K-9 a K-11)

- **LRCLIB** (sin clave; cabecera `Lrclib-Client`): primero `/api/get` exacto (título, artista, álbum, duración); si no está, `/api/search` eligiendo la duración más cercana (±8 s), sincronizada antes que plana. Spotify no da letras en su API pública y su vía interna viola sus condiciones: descartado.
- Una petición por canción: 1,5 s de espera tras el cambio de pista (saltar deprisa no pide nada), caché en memoria de 80 pistas (también los «no hay»); un fallo de red no se guarda. Sale del PC solo título, artista, álbum y duración, y solo con Letras y Música encendidas: está en Privacidad y en el aviso (`CONSENT_VERSION` 2: se vuelve a pedir una vez).
- Lectura acotada (QA 199–201): 2000 líneas, 32 tiempos por línea, 300 caracteres por línea, nada más allá de un día; la respuesta se lee a trozos hasta 512 KB; ninguna marca rara puede tumbar la tarea. La respuesta de una pista vieja nunca llega después que la de la nueva (se emite bajo el candado, QA 202).
- Música: karaoke (línea actual, anterior y siguiente; clic = saltar a esa línea), el bloque no encoge ni crece al cambiar de canción. Notch/isla cerrados: la línea actual entre la portada y el medidor, sin marquesina; el notch se ensancha a 336/340 px solo mientras hay línea. Letras planas: el mismo bloque desplazable, sin fingir sincronía.

### La isla partida (K-6, K-12)

- Solo en modo Isla: con dos cosas a la vez, la segunda (en el orden del usuario, nunca el reloj ni una gemela) va en una burbuja de 30 px a 6 px de la píldora, que se corre para que el conjunto siga centrado; brota con el filtro líquido y un clic en ella abre su página. El notch es una pestaña y no se parte.
- La píldora dice qué aviso espera: la campana naranja de un recordatorio, el calendario rojo de un evento, el rayo verde de una automatización (QA 211).

### Nota rápida y recordatorios (K-7, K-14)

- **Nota**: una sola, de texto, en `state/note.json` (20 000 caracteres, se escribe 0,5 s después de dejar de teclear), página propia y atajo opcional (Ajustes › Teclado y portapapeles). Nunca va a la IA salvo que el usuario la pegue. «Copiar» usa `note_copy`, que copia la nota guardada: la página no puede poner otro texto en el portapapeles (QA 208).
- **Recordatorios**: hora o plazo + texto en español, inglés y catalán a la vez («a las 17:00», «en 20 min», «mañana a las 9», «el lunes a las 10», «en 2 horas y 30 minutos», «in 2 days at 10am»). Se ponen en el temporizador, en la paleta (si lo escrito suena a recordatorio) y con la acción del chat `set_reminder` (con permiso, como las demás). `state/reminders.json`, 50 como mucho, hasta un año; aviso con campana y sonido `reminder` propio.
- La hora como se quiere decir (QA 203): hoy, la primera de sus dos lecturas que queda por llegar; otro día, de la una a las seis es la tarde y de las siete a las once la mañana; el día de la semana que es hoy, esta tarde si aún no ha pasado. Un plazo de horas, minutos o segundos cuenta tiempo real; uno de días enteros es un día y admite una hora. Al cambiar la hora, la que el reloj se salta pasa al otro lado del salto y la que se repite es la primera (`wall_ms`, QA 205).
- El que vence con ASTRA cerrado se dice al arrancar: lo dicho antes de que la página de la gota escuche espera y va con su arranque (`surface::notice`, `BootInfo.notices`), y la gota se abre sola con él (QA 198). Lo mismo vale para un evento o una nota de automatización en los primeros segundos.

### Animaciones (fase 6)

- Cambio de página con dirección (la nueva entra por su lado con un poco de muelle, la vieja sale por el otro; una alerta llega desde el fondo), números que ruedan por carácter (reloj, temperatura, temporizador, notch/isla), carátula y título que se deslizan según siguiente/anterior, una actividad nueva entra con un pequeño salto. `transform` y `opacity`, más un desenfoque breve en las cifras que cambian (solo durante el cambio, nunca en bucle); «Mínimas» y el movimiento reducido lo quitan.

### Recorte (K-15)

- `ms-screenclip:` está obsoleto desde el 1 de mayo de 2025 y su sustituto (`ms-screenclip://capture/…`) solo responde a apps empaquetadas (MSIX): ASTRA recorta con lo suyo. «Recortar» en Archivos (y en la paleta) abre una capa transparente sobre el monitor de la gota; se arrastra un rectángulo (Intro: pantalla entera; Esc, clic derecho, cerrar la capa o dos minutos: nada) y esa zona se copia como la captura del chat (`capture::screen`, ASTRA fuera), a resolución completa, en la carpeta de capturas: el vigilante la trae a Archivos con su OCR.
- Un recorte cada vez; en Windows la capa se excluye de la captura (`WDA_EXCLUDEFROMCAPTURE`) y solo se oculta; donde no se puede, se destruye y se esperan 180 ms. Cerrar la capa sin elegir cuenta como Esc al momento, por número de recorte (QA 206–207). Sin copia al portapapeles. No en Wayland (el sistema no deja leer la pantalla).

### Batería Bluetooth (K-16)

- Windows no la publica en ninguna API documentada; la propiedad de dispositivo `{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2` (un byte, %) que rellenan muchos auriculares se lee con SetupAPI (funciones públicas de `windows` 0.62). De momento solo la sonda (`probe.cmd`, solo lectura): se enseña en Sistema y en el notch (por debajo del 20 %) únicamente si algún dispositivo de Jose la da. No enseñar algo que no se pudo comprobar.

### Una página oculta pedida por su nombre

- Si el usuario oculta una página (Ajustes › Gota) y luego la pide por su nombre —el atajo de la nota, «Recordatorio» en la paleta, el temporizador al sonar—, la página está mientras es la pedida, en su sitio; los puntos vuelven a ocultarla al cerrar la gota (QA 210).

## Lo que no cambia

- Rendimiento antes que efecto: el filtro líquido nunca está activo en reposo; nada anima `width`, `height` ni `filter` en bucle.
- Nada sale del PC sin decirlo: la única red nueva es LRCLIB (en Privacidad, en el aviso y con interruptor). La nota, los recordatorios y los recortes se quedan en el PC.
- Una API de Windows solo si está en `windows` 0.62 y se comprobó; cada texto en los tres catálogos.
