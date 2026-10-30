# Plan — Ronda K: la gota de verdad, Hoy como la app Tiempo, letras, isla partida, nota, recordatorios y más animación

> Estado: **aprobado** (30 oct 2026). Jose: "Piensa en más cosas que podemos meterle… mejora todas las animaciones… la gota está hecha muy mal, no parece una gota de agua… el apartado del tiempo lo veo muy cutre, molaría algo rollo Apple como la app del iPhone… envía capturas por el chat… letras de la canción a la vez que suena". Eligió: gota **lágrima + efecto líquido al salir**; Hoy con **cielo con gradiente según tiempo y hora**, bloques **por horas, 10 días con barras y fichas de detalle** (sin calidad del aire); **letras encendidas de serie** (LRCLIB); **letra actual en la isla/notch cerrados** e **isla partida en dos**; **nota rápida** y **recordatorios con texto**; **captura nueva desde Archivos** y **batería Bluetooth**. Fuera (no elegido): ecualizador con audio real, rueda = volumen, portapapeles con imágenes, historial de conversaciones, hora en otras ciudades, descansos de pantalla, calidad del aire.

## Investigado

| Pregunta | Respuesta | Fuente |
|---|---|---|
| ¿Letras por Spotify? | No: la API pública de Spotify no da letras; la vía interna (Musixmatch con cookie) viola sus condiciones. | Documentación de Spotify Web API; decisión: no |
| Letras sincronizadas libres | **LRCLIB** (`lrclib.net/api/get?artist_name&track_name&album_name&duration`, y `/api/search`): JSON con `syncedLyrics` (LRC `[mm:ss.xx] texto`) y `plainLyrics`; sin clave; pide identificarse con `Lrclib-Client`. Probado desde la nube (Coldplay/Yellow, The Weeknd/Blinding Lights: 20 resultados, sincronizadas). | `curl` 30 oct |
| Posición de la canción | La sesión multimedia de Windows (SMTC) da posición y duración; la UI ya interpola (`state/mediaTime.ts`, la barra de búsqueda). | código |
| Previsión ampliada | Open-Meteo `forecast`: `hourly=temperature_2m,weather_code,precipitation_probability,is_day`, `daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,uv_index_max,precipitation_probability_max`, `current=…,apparent_temperature,relative_humidity_2m,wind_speed_10m,wind_direction_10m,uv_index,precipitation`, `forecast_days=10`, `timezone=auto`. (La IP de la nube agotó hoy su cuota diaria: pruebas con fixtures y un servidor local.) | docs de Open-Meteo; `curl` (límite diario) |
| Recorte de Windows desde una app | URI `ms-screenclip:` abre el recorte (Win+Mayús+S). Solo Windows. | docs de Microsoft (esquemas URI) |
| Batería Bluetooth | Propiedad de dispositivo `{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2` (`DEVPKEY_Bluetooth_Battery`) en `DeviceInformation` para dispositivos emparejados que la publican (auriculares HFP, algunos ratones/mandos); BLE: servicio GATT Battery (0x180F) con `Windows.Devices.Bluetooth.GenericAttributeProfile`. Se comprueba en `windows` 0.62 en la fase 7. | docs de Microsoft |
| Efecto "goo" | `feGaussianBlur` + `feColorMatrix` (alfa × 18 − 7) sobre un `<g>` con la gota y una película en el borde; región del filtro = caja del grupo (pequeña); solo mientras la gota sale o entra. | técnica estándar SVG |

## Fases (riesgo primero; cada una con capturas enviadas por el chat)

| # | Fase | Verificación |
|---|---|---|
| 1 | **La gota**: lágrima (`closedDrop` v2: bulbo 13/16 px, cuello largo y fino, lados con `bulge`; con separación > 0 la gota icónica con la punta arriba 💧, con 0 la gota colgante con menisco), brillo y sombra (`#sheen` con degradado radial + destello), filtro líquido al salir/entrar/desprenderse, gotita que cae al irse, onda al abrir | tests de `layout` (silueta, límites), capturas en Linux (reposo, hover, abriendo), medir CPU en reposo (0 fotogramas) |
| 2 | **Hoy como Tiempo**: Rust pide por horas/10 días/detalles; `Weather` crece (compatible); UI: cielo por condición y hora, ahora, franja por horas, 10 días con barras, fichas (UV, viento, humedad, sensación, amanecer/anochecer, precipitación), eventos; animación del cielo solo abierta; arreglo del reloj de 12 h | tests `parse_forecast` (fixture nueva), vitest, capturas con servidor local |
| 3 | **Letras**: `astra-core::lyrics` (LRC → líneas; test), `astra-app::lyrics` (LRCLIB con caché, debounce, `Lrclib-Client`), evento `astra://lyrics`; Música: karaoke (línea actual, anterior y siguiente, clic = saltar); isla/notch cerrados: la línea actual; función `lyrics` (Funciones, de serie), Privacidad + aviso (`CONSENT_VERSION`+1) | tests de LRC y de elección de resultado; vitest de la línea actual por posición; Linux en vivo con MPRIS simulado |
| 4 | **Isla partida**: `secondary` en `Activity` (segunda actividad), burbuja a la derecha que brota con muelle (goo en la transición), clic en la burbuja abre su vista; solo en modo Isla | tests de `notchActivity` (primaria + secundaria), `layout` (dos subtrazos), capturas |
| 5 | **Nota rápida** (vista `note`, `state/note.json`, atajo `note`) y **recordatorios** (`astra-core::reminders`: análisis «a las 17:00», «en 20 min», «mañana a las 9» es/en/ca; `state/reminders.json`; programador; aviso + sonido; paleta y acción del chat `remind`; lista en Temporizador) | tests del analizador y del programador; capturas |
| 6 | **Animaciones**: apertura/cierre con rebote líquido, cambio de vista con profundidad, números que ruedan (hora, temperatura), carátula que se desliza al cambiar de canción, isla que crece como iOS | revisión de cada CSS; capturas/fotogramas |
| 7 | **Captura nueva** (Archivos → `ms-screenclip:`) y **batería Bluetooth** (Sistema; notch si baja del 20 %) | sonda en el PC de Jose (`probe`), tests |
| 8 | **Bugs**: revisión por áreas y arreglos (empezando por el reloj de 12 h en Hoy) | QA.md |
| 9 | **0.3.0-beta.5**: novedades es/en/ca, Privacidad (fila de letras), QA, ADR 0021, M2, versión; `check.cmd` en el PC; aviso a Jose para `publish.cmd` | `release_checks`; `check.log` RESULT OK |

## Decisiones

| # | Decisión | Elegido | Por qué |
|---|---|---|---|
| K-1 | ~~La gota con separación > 0~~ (sustituida por K-13) | La gota icónica: punta arriba, bulbo abajo (💧), flotando bajo el borde; sale del borde unida a él (goo) y se desprende al llegar | Es la silueta que todo el mundo reconoce como gota; la separación la pidió Jose |
| K-2 | ~~La gota con separación 0~~ (sustituida por K-13) | Colgante: menisco cóncavo en el borde, cuello fino, bulbo redondo | Una gota que cuelga del techo |
| K-3 | ~~Líquido~~ (el brillo, fuera por K-13; el filtro sigue) | Degradado radial y destello sobre la forma (sin filtros en reposo); el filtro goo solo mientras sale/entra/se desprende (`e` en movimiento) | Jose eligió el efecto; el coste se limita a las transiciones |
| K-4 | Hoy | Cielo pintado dentro del panel (la gota sigue negra o blanca); por horas, 10 días, fichas; sin calidad del aire | Elegido |
| K-5 | Letras | LRCLIB, de serie, con interruptor en Funciones; qué sale: título, artista, álbum y duración; en Privacidad y en el aviso (versión +1) | Elegido; honestidad con lo que sale del PC |
| K-6 | Isla partida | Solo en modo Isla; burbuja de 30 px a 6 px de la píldora con la segunda actividad; clic abre esa vista | Como el iPhone; el notch es una pestaña, no se parte |
| K-7 | Recordatorios | Hora o plazo + texto, locales; aviso en la gota y sonido `notice`; sobreviven al reinicio | Elegido |
| K-8 | Versión | 0.3.0-beta.5 | beta.4 lista para publicar |
| K-9 | Letras: qué se pide y cuándo | `/api/get` exacto (título, artista, álbum, duración) y, si no está, `/api/search` eligiendo el resultado de duración más cercana (±8 s), sincronizado antes que plano; 1,5 s de espera tras el cambio de pista; caché en memoria (80 pistas, también los "no hay"); un fallo de red no se guarda | Una petición por canción, ninguna al saltar deprisa por una lista; el título nunca va a los registros |
| K-10 | Letras en el notch/isla cerrados | La línea actual entre la portada y el medidor; el notch se ensancha a 336/340 px solo mientras hay línea; sin marquesina (puntos suspensivos) | Legible sin animar texto en bucle; la anchura vuelve sola cuando la canción no tiene letra |
| K-11 | Letras planas (sin tiempos) | El mismo bloque, desplazable con la rueda (`.scrolls`), sin karaoke | No fingir sincronía donde no la hay |
| K-12 | Isla partida: qué va en la burbuja | La segunda cosa que pasa en el orden del usuario (Ajustes › Gota), nunca el reloj ni una gemela de la primera; solo su dibujo (portada, anillo, icono); la píldora se corre 18 px a la izquierda para que el conjunto siga centrado; brota del extremo derecho con el filtro líquido y se desprende (muelle `island`); al abrir, el panel se la traga | Como el iPhone; una hora no cabe en 30 px |
| K-13 | La gota, revisada (30 oct, Jose: «no quiero que sea una gota literalmente… me refería al estilo»; «ese brillo… lo quiero negro totalmente») | No es un dibujo de gota: una perla negra y mate que cuelga del borde (separación 0: menisco pequeño, sin cuello, fondo redondo) o un canto rodado que flota (con separación). Lo líquido es el movimiento: muelles, se estira al salir y se aplasta al volver, se inclina tras el puntero, el filtro la une al borde al salir y al entrar, una gotita al irse, una onda al pulsar. Sin brillo ni destello en la gota, el notch y la isla, y sin el filo claro de 1,5 px: negro total (un filo solo con «Aumentar el contraste»; el tono blanco conserva su borde) | Lo pidió Jose; el estilo es del movimiento, no del dibujo |
| K-14 | Nota y recordatorios | Una sola nota (texto, `state/note.json`, se escribe 0,5 s después de dejar de teclear, 20 000 caracteres); recordatorios en el temporizador (campo + lista), en la paleta (si lo escrito suena a recordatorio) y como acción del chat `set_reminder` (con permiso, como las demás); `state/reminders.json`, 50 como mucho, hasta un año; el que venció con ASTRA cerrado salta al abrir; aviso con campana y sonido `reminder` propio | Elegido por Jose; todo en el PC (Privacidad › Qué se queda) |

## Siempre / Nunca

- Siempre: una silueta por `shapePath`; cada texto en los tres catálogos; movimiento reducido respetado; el filtro goo nunca activo en reposo; cada nuevo destino de red en Privacidad y en el aviso.
- Nunca: API de Windows sin comprobar en `windows` 0.62; la vía interna de Spotify; animar `filter`/`width`/`height` en bucle salvo el goo en transición.

## Progreso

| Fase | Estado | Commit |
|---|---|---|
| 1 La gota | hecha y revisada (K-13: perla mate, negro total); verificada en Linux (reposo, hover, salida con goo, gotita, apertura) y previews | 883627a, 17072d3 |
| 2 Hoy como Tiempo | hecha; `parse_forecast` con fixture nueva, capturas día/noche/lluvia/nieve (Playwright); en vivo pendiente de cuota de Open-Meteo | d5c2095 |
| 3 Letras | hecha; tests de LRC/elección, vitest de la línea actual; en vivo en Linux con MPRIS simulado: *Yellow* (49 líneas sincronizadas, LRCLIB), isla cerrada con la línea, karaoke, clic = salto (`SetPosition`), pausa, pista sin letra (*Clair de lune*), vuelta a la primera desde la caché; el aviso v2 se pide de nuevo | fcb8a28 |
| 4 Isla partida | hecha; tests de `notchActivities` (primaria + secundaria) y de `layout` (dos subtrazos, centrado, brote, tragada al abrir); capturas del brote (goo) en el navegador; en vivo en Linux: temporizador en la píldora + música en la burbuja, clic en la burbuja abre Música | 73b01a4 |
| 5 Nota y recordatorios | hecha; tests del analizador (es/en/ca: plazos, horas, días, «de la tarde», «y media», frases sin hora o pasadas), de la lista, de la paleta y del texto de la hora; en vivo en Linux: «en 1 min probar ASTRA» salta a su hora (aviso con campana naranja y sonido `reminder`), la frase sin hora lo dice, la nota sobrevive a un reinicio | da9d17b |
| 6 Animaciones | hecha: cambio de página con dirección (la nueva entra por su lado con un poco de muelle, la vieja sale por el otro; una alerta llega desde el fondo), números que ruedan (reloj y temperatura de Hoy, temporizador, notch/isla), carátula y título que se deslizan según siguiente/anterior, una actividad nueva entra con un pequeño salto en el notch/isla, el bloque de la letra no encoge y crece al cambiar de canción; la apertura y la isla ya rebotaban con sus muelles (sin cambios). Fotogramas en el navegador y en vivo en Linux; arreglado QA 197 | (fase 6) |
| 7–9 | pendientes | — |
