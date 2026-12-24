# Rendimiento: memoria

Cuánta memoria gasta ASTRA, dónde se va y cómo medirla en Windows.

## Presupuesto

| Parte | Objetivo en reposo | Notas |
|---|---|---|
| `astra.exe` (Rust) | ≤ 40 MB | También con «Oye ASTRA» activado y en silencio: el modelo Whisper (Rápido ~150 MB, Mejor ~290 MB) solo está en memoria mientras lee algo y 3 s después (15 s tras un dictado). |
| WebView2 de la gota (navegador, GPU, renderizador, red, almacenamiento…) | ≤ 200 MB de memoria privada | Un solo entorno WebView2 para todas las ventanas (los mismos `BROWSER_ARGS`). |
| Ajustes, asistente, recorte | 0 MB cerrados | Se crean al abrirlos y se destruyen al cerrarlos: no queda ningún renderizador oculto. |
| Heap JS de la página de la gota | ≤ 8 MB | Medido: 3,6–4,1 MB (ver abajo). |

Referencia anterior (0.2.0, QA): 264 MB de memoria privada, 488 MB de working set, ASTRA + 7 procesos de WebView2.

## Qué se hizo (rama `fix/ram`)

| Qué | Dónde | Ahorro esperado |
|---|---|---|
| **WebView2 de la gota en Low cuando reposa.** Pasados 30 s con el panel cerrado, el puntero lejos del borde y sin aviso, la gota pide `MemoryUsageTargetLevel = Low` (`ICoreWebView2_19`); en cuanto el puntero se acerca, el panel se abre o llega un aviso, vuelve a Normal. Los scripts siguen funcionando (música, temporizadores), como dice la documentación de Microsoft. | `crates/astra-app/src/memory.rs`, `surface.rs` (`Driver::tick`) | Microsoft habla de una reducción «significativa»: el motor suelta cachés y recorta lo que tiene en RAM. Hay que medirlo en Windows (ver abajo). |
| **Ajustes en Low si se queda detrás** de otras ventanas más de 20 s; Normal en cuanto vuelve al frente. | `memory.rs` (`low_when_unfocused`), `settings.rs` | Lo mismo para el renderizador de Ajustes cuando se deja abierto. |
| **Sin renderizador de reserva**: `--disable-features=…,SpareRendererForSitePerProcess` (WebView2 mantiene, si no, un renderizador caliente de más para una ventana que quizá no se abra nunca). Mismos argumentos en tauri.conf.json y `BROWSER_ARGS` (un test lo comprueba). | `tauri.conf.json`, `settings.rs` | Un proceso de renderizador menos (decenas de MB). Ajustes tarda unos ms más en abrirse. |
| **Un solo Whisper en memoria.** «Oye ASTRA» y el dictado comparten la misma copia del modelo (`dictation::shared_model`); antes, dictar con «Oye ASTRA» activado cargaba una segunda copia durante 2 min. | `dictation.rs`, `voice.rs` | 150–290 MB menos en ese caso. |
| **Whisper solo mientras hace falta.** Con «Oye ASTRA» el modelo se quedaba cargado siempre. Ahora el filtro de voz escucha sin él; se carga (0,1–0,2 s) cuando hay una frase que leer y se suelta a los 3 s. La frase de activación se puntúa contra las formas conocidas en vez de transcribirse. | `voice.rs` (`Reader`), `whisper.rs` (`wake_score`), `wake.rs` | Medido en la app (build de depuración, «Mejor», audio grabado): ~46 MB privados en espera; ~300–340 MB durante 3–5 s al leer una frase. |
| **Steam: la carátula una vez por juego.** Durante una descarga, cada actualización (cada 2 s) llevaba la carátula entera como data URL (hasta ~0,5 MB); ahora solo la primera, y la página conserva la que tiene. Caché de carátulas: 8 como mucho (antes 64, hasta ~34 MB). | `steam.rs`, `ui/src/state/steam.ts` | ~16 MB por minuto de cadenas que se serializaban en Rust y se evaluaban en la página; pico de heap JS medido 17,5 → 2,1 MB. |
| **Sonidos: el AudioContext se suspende** 4 s después del último sonido y se reanuda con el siguiente. Un contexto en marcha mantiene abierta la salida de audio y un hilo dibujando silencio. | `ui/src/shared/sound.ts` | CPU y el flujo de audio abierto; el proceso de audio de WebView2 no se cierra por ello (medido en Chrome). |

Ya estaba bien y no se tocó: los logos de notificaciones y la portada de la música se mandan una vez (no en cada actualización); el historial del portapapeles (30 × 100 KB), la caché de letras (80), las miniaturas de archivos (60 × 160 px), el anillo de logs (600 líneas) y la lista de notificaciones (100) tienen tope.

Pendiente de decidir (no se cambió): una captura que solo está en el portapapeles guarda sus píxeles (una pantalla 4K son ~33 MB) hasta que se cierra su miniatura; hace falta para «Guardar» y «Copiar».

## Medido aquí (Linux, Chrome sin pantalla, build de producción)

`?island`, `?island&media`, `?island&notifications`, `?island&steam`, 60 s cada una, antes y después:

| Página | Heap JS tras GC (antes → después) | Nodos |
|---|---|---|
| `?island` | 3,65 → 3,65 MB | 212 |
| `?island&media` | 4,07 → 4,07 MB | 349 |
| `?island&notifications` | 3,73 → 3,73 MB | 194 |
| `?island&steam` | 3,89 → 3,89 MB | 264 |

El heap JS es pequeño: la memoria de ASTRA está en los procesos de WebView2 (y en Whisper cuando está cargado), no en la página. Por eso los cambios van a WebView2 y a Rust.

Steam, simulado (30 actualizaciones, como en 60 s de descarga): con la carátula en cada una, 16 MB enviados y pico de heap 17,5 MB; con la carátula una vez, 0,5 MB y 2,1 MB.

## Cómo medir en Windows

```
tools\dev\perf.cmd 60 "reposo"
```

Escribe en `.astra-dev\perf.log` la línea de siempre (CPU, working set, memoria privada) y, debajo, una línea por tipo de proceso con su **memoria como la enseña el Administrador de tareas** (working set privado) y su memoria privada (el formato; las cifras son de ejemplo, no una medida):

```
  memoria (Administrador de tareas) 180.3 MB en total:
    renderer     ×1     70.2 MB  (privada 85.0 MB)
    gpu          ×1     45.1 MB  (privada 60.3 MB)
    browser      ×1     30.0 MB  (privada 35.2 MB)
    astra        ×1     20.5 MB  (privada 25.1 MB)
    …
```

Para ver el efecto de cada cambio:

1. **Low en reposo**: abrir y cerrar la gota, alejar el puntero y medir a los 10 s (`perf.cmd 10 "recién cerrada"`) y a los 60 s (`perf.cmd 30 "en reposo"`): el renderizador y la GPU deberían bajar en la segunda. Acercar el puntero: la gota se abre igual de rápido que antes.
2. **Sin renderizador de reserva**: contar los `renderer` con Ajustes cerrado (antes 2, ahora 1) y con Ajustes abierto.
3. **Whisper**: con «Oye ASTRA» activado y en silencio, `astra` se queda como sin él; al decir la frase sube 150–300 MB y a los pocos segundos vuelve a bajar. Se puede probar sin micrófono con un build de depuración (`npx tauri build --debug --no-bundle`): `ASTRA_MIC_FILE` es un WAV (16 kHz, mono, 16 bits) que se oye como si fuera el micro, y `ASTRA_DATA_DIR` otra carpeta de datos, para no tocar la tuya.
4. **Steam**: durante una descarga, la carátula se ve igual y la CPU de `renderer` baja.
5. **Sonido**: tras un aviso con sonido, a los 5 s la CPU del proceso `audio` vuelve a 0.
