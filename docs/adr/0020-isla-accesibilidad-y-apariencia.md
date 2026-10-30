# ADR 0020 — Ronda J: la isla, la accesibilidad, el color de la gota y el acento, el catalán

- Estado: aceptada (30 oct 2026). Plan y registro: [`docs/dev/plan-ronda-j.md`](../dev/plan-ronda-j.md).
- Contexto: con la beta.3 publicada, Jose pidió "mejorarlo todo muchísimo más": más accesibilidad, animaciones muy Apple, una apariencia como la Dynamic Island del iPhone con previews para elegir, e ideas. Eligió una página nueva de Accesibilidad y, de las ideas, todas: tiempo y batería en el notch/isla, el acento de Windows, el catalán y la gota en blanco.

## Decisiones

### La isla (`DisplayMode::Island`)

- Una tercera forma, no una variante del notch: una píldora de 160 × 30 px (236 con actividad) que flota **7 px bajo el borde**, con el radio completo y sin orejas. Se hincha 8 px al pasar el ratón y baja 2; al salir, rebota. Se abre en un panel flotante con las cuatro esquinas a 30 px; el contenido se coloca desde `max(0, dy)` para que el bloque compacto no pise el hueco.
- La silueta sale de `layout.ts` (`closedIsland`, `islandShape`) y pasa por el único `shapePath`: nada se dibuja dos veces. Muelle propio (`springs.island`, respuesta 0,5, amortiguación 0,66): más blando que el del notch.
- Para el driver es **fija** como el notch (`DisplayMode::is_fixed()`): mismas opciones de pantalla, misma regla de reposo, espejos en las otras pantallas pintados como píldora (`Mirror.gap`). La separación de la gota (Ajustes › Gota) no la afecta: su hueco es parte de la forma.
- No se divide en dos píldoras para dos actividades: sería inventar más de lo pedido.

### Previews para elegir la forma

- `ShapePreview`: un SVG con la silueta real a dos tercios, movido por los mismos muelles. La forma elegida se ve abierta; la que está bajo el puntero, despierta; con movimiento reducido, quieta. Tres tarjetas (`ShapeChooser`) en Ajustes › Gota y en el setup.

### Accesibilidad (página nueva, sección "Tu PC")

- **Tamaño del texto**: Como Windows / 100 / 115 / 130 / 150 %. Se aplica con CSS `zoom`: en el panel de la gota, al `.panel` dentro de `.content` (así `.content` sigue colocado y recortado en px de pantalla y el controlador agranda la forma por el mismo factor; una vista alta al 150 % se acota a lo que cabe en la ventana de 480 px); en Ajustes y el setup, a la raíz, y sus ventanas se abren (o crecen) a 920 × 640 × escala hasta lo que quepa en la pantalla. "Como Windows" lee `UISettings.TextScaleFactor` (100–225 %) acotado a 150 %. El notch y la isla cerrados no escalan: 28–30 px.
- **Aumentar el contraste** y **Reducir la transparencia**, cada uno con su "Seguir a Windows" (`AccessibilitySettings.HighContrast`, `UISettings.AdvancedEffectsEnabled`), encendido de serie: el ajuste de Windows manda si el propio está en normal. El contraste en el panel es un multiplicador de alfa (`--ct` 1,5 para el texto secundario, `--cl` 2 para líneas, rellenos y hilos), en Ajustes un juego de tokens; la opacidad pinta un fondo sólido sobre el Mica.
- **Colores forzados**: la gota los ignora (`forced-color-adjust: none`) y usa su paleta con el contraste subido (texto negro sobre gota negra no es una opción); Ajustes y el setup toman los del sistema (`forced-colors`).
- **Formas además de color**: cada estado de agente y de la actividad del notch tiene una máscara (check, aspa, «!», «?», pausa, anillo, diana). **Foco**: un anillo con el acento para todo control del panel (3 px con contraste).
- **Windows avisa en vivo**: `look::watch_look` registra los cuatro eventos WinRT y `SystemEvent::Look` refresca `SystemLook` y redibuja; las ventanas crecen si el tamaño del texto subió.
- El **Movimiento** se muda aquí entero; Apariencia deja una fila que enlaza. Un ajuste vive en un solo sitio (ADR 0011).

### Apariencia: color de la gota y acento

- La paleta del panel está tokenizada: `--fg`/`--bg` son tripletas rgb y cada color es `rgb(var(--fg) / α)` con la misma α de antes; `#fff`/`#000` sueltos pasaron por el mismo tamiz. Tono **claro**: `#f2f2f5` con texto negro y trazo a 0,16; los botones "primarios" invertidos se invierten con él. "Según el tema" sigue al tema de ASTRA (y, con "Sistema", al de las apps de Windows: `UIColorType::Background`). Los espejos se pintan del mismo color (BGRA premultiplicado).
- **Acento**: el de Windows (`UIColorType::Accent`, de serie) o el azul de ASTRA; el texto sobre él es negro o blanco según su luminancia. En Linux no hay acento del sistema: azul de ASTRA. La música sigue usando el color de la carátula.

### Tiempo y batería en el notch/isla

- `NotchItem::Weather` (dibujo del cielo + temperatura, de la ciudad de Hoy) y `NotchItem::Battery` (nivel; verde cargando, rojo ≤ 20 %; solo portátiles, y solo mientras se usa o se carga: enchufado y lleno no dice nada). Como el reloj, **apagados de serie**: un elemento que siempre tiene algo que enseñar dejaría el notch ocupado; a los usuarios de antes les aparecen detrás de la música, apagados.

### Movimiento

- Listas en cascada (`--i` por fila, `--stagger` 26 ms, 8 filas como mucho; 16 ms en la paleta, que sigue al teclado); el contenido del panel se asienta 6 px al abrirse; `:active` en filas; el cambio de vista desenfoca 6 px y nada en "Mínimas"; los pasos del setup son elementos nuevos que entran desde el lado hacia el que se va; los grupos de Ajustes entran tras su título. El preajuste llega al CSS por `data-preset`; el movimiento reducido de ASTRA, también a Ajustes y al setup (`data-reduced`).

### Catalán

- `locales/ca-ES.json`, 1550 frases, variedad central, tratamiento de "tu". `ca-ES-valencia`, `ca-AD` y `ca` caen en él. Los tests de paridad comprueban claves y marcadores en los tres catálogos (Rust y UI).

## Lo que no cambia

- Rendimiento antes que efecto: ninguna animación nueva anima `width`, `height` ni `filter` en bucle; el zoom es una propiedad de composición y la cascada son retardos.
- Una API de Windows solo si está en `windows` 0.62 (`UI_ViewManagement`: `UISettings`, `AccessibilitySettings`, `UIColorType`); un solo escritor del estilo de la ventana (ADR 0019); textos solo en los catálogos.
