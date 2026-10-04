# ADR 0002 — Ventana del Bubble: cuadrado centrado en el ancla, movido desde Rust

- Estado: aceptada para M1, pendiente de validar con medidas (spike S1)
- Contexto: el Bubble se arrastra, tiene inercia y hace snap, y al expandirse crece hacia el interior de la pantalla. Mover una ventana del SO a 60+ fps sin tirones y sin que el contenido "salte" es el riesgo R1.
- Decisión:
  1. La ventana `surface` es un cuadrado de `bubble.windowSize` (720) px lógicos **centrado en el ancla** (centro de la burbuja). El ancla es siempre el centro de la página → el contenido nunca se recoloca mientras la ventana se mueve, y la tarjeta expandida cabe en cualquier dirección sin redimensionar la ventana.
  2. Arrastre, inercia y snap los ejecuta un hilo de Rust (`astra-bubble`) sincronizado con `DwmFlush` (vsync) y `SetWindowPos(SWP_ASYNCWINDOWPOS)`. Sin IPC en el bucle crítico.
  3. La UI solo recibe eventos (placement, cursor, drag) para la deformación visual (escala, squash & stretch) y reporta la forma para el click-through, que Rust decide en el mismo tick que lee el cursor (patrón de Coucou).
  4. Proximidad en reposo: sondeo de `GetCursorPos` a ~12 Hz sin IPC; 125 Hz solo cerca del Bubble. Sin franja de activación (no roba clics en el borde) y sin hooks de bajo nivel.
  5. Atracado: la página se recorta al monitor (`clip-path`) y la forma de hit-test también, para que la mitad escondida nunca aparezca ni capture clics en el monitor vecino.
- Alternativas: "escenario" transparente del tamaño del monitor (física solo en TS) — descartada de momento por el coste de composición y el impacto en *independent flip* de juegos en ventana; Raw Input (`RIDEV_INPUTSINK`) — candidata si el sondeo no cumple el objetivo de CPU.
- Riesgo conocido: con monitores de DPI distinto, una ventana que cruza la frontera puede cambiar de escala; se reubica en `WM_DPICHANGED`. A medir.
