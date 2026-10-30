# Plan — decimoquinta ronda (ronda J): Isla Dinámica, accesibilidad, movimiento, acento, gota clara, catalán — 0.3.0-beta.4

> Estado: **aprobado** (29 oct 2026). Jose: "Sigue mejorándolo todo muchísimo más. Añade más opciones de accesibilidad. Mejores animaciones, muy Apple, muy profesional. Otra apariencia para el notch y la gota como el Dynamic Island de iPhone, literal. Previews al elegir el tipo de gota o notch. Piensa ideas de qué meter/mejorar." Eligió: página nueva **Accesibilidad**; de las ideas, **todas** (tiempo y batería en el notch/isla, color de acento de Windows, catalán, gota/isla en blanco); animaciones: "mejora lo que veas" + abrir/cerrar + cambios de página + Ajustes y setup. La 0.3.0-beta.3 está publicada.

## Investigado (29 oct 2026)

| Pieza | Qué hay | Consecuencia |
|---|---|---|
| Geometría | Una sola silueta (`layout.ts`): gota o notch pegados al borde con orejas, o **flotando** con las esquinas de arriba redondeadas (`rt`, usado por la separación de la gota). El panel abierto sale de la misma silueta | La **isla** es la misma silueta flotando siempre, con radio completo (una píldora) y el panel abierto con las cuatro esquinas redondas: sin tocar el trazador |
| Rust y la isla | El driver solo distingue `notch` (fija, siempre a la vista, sin zona del borde) de `bubble`. Los espejos de otras pantallas (`mirror.rs`) muestrean la silueta del notch con orejas | `DisplayMode::Island` se trata como el notch en el driver; los espejos aprenden a dibujar la píldora flotante |
| Elegir la forma | Ajustes › Gota: un segmentado de texto. Setup: tarjetas con un dibujo fijo | Un `ShapePreview` común que dibuja la forma **real** (`shapePath`) en una pantallita, se hincha al pasar el ratón y se abre al pulsarlo; en Ajustes y en el setup |
| Accesibilidad hoy | Movimiento (presets + seguir "Efectos de animación" de Windows, `SPI_GETCLIENTAREAANIMATION`); `prefers-reduced-motion`; `forced-colors` solo en Ajustes; sin tamaño de texto, sin contraste, sin transparencia; estados de agente solo por color | `Windows.UI.ViewManagement.UISettings` (`TextScaleFactor`, `AdvancedEffectsEnabled`, `GetColorValue(Accent)`, con sus eventos) y `AccessibilitySettings.HighContrast` existen en `windows` 0.62 y funcionan sin identidad de paquete |
| Tamaño del texto | El panel tiene tamaños fijos por vista (px); la gota mide su forma en px de ventana | `zoom` CSS en el contenido del panel (y en Ajustes y el setup); el tamaño de la vista × escala en el controlador; el recorte dividido por la escala. El notch/isla cerrados no se escalan (28 px de alto) |
| Transparencia | Mica solo decora: la página pinta un fondo opaco con `data-mica=false` | "Reducir transparencia" = `data-mica=false` + panel/gota sin vidrio; seguir `AdvancedEffectsEnabled` |
| Colores de la gota | `fill: #000` y `rgba(255, 255, 255, α)` literal en ~15 CSS de las vistas | Variables `--fg` (componentes RGB) y `--drop-fill`/`--drop-stroke`: la gota blanca es otro juego de valores (`data-tone`) |
| Acento | Ajustes usa `--accent: #0a84ff` fijo; la gota usa el color de la carátula para la música | `--accent` del acento de Windows (opción "Windows" / "ASTRA") en las tres ventanas |
| Idiomas | `BUNDLED` en `i18n.rs` y `i18n.ts`; 1502 frases, 55k caracteres; test de paridad es/en; `SUP` de los tests ya contiene `ca-ES` | `ca-ES` como tercer idioma: traducción completa, paridad de claves para las tres, recomendación `ca` → `ca-ES` |
| Movimiento | Muelles bien construidos (`Spring`, `physics.json`); vistas con fundido+blur+escala; filas de listas con `nf-in`/`fl-in` sin escalonar; `.view` difumina 8 px (caro en GPUs flojas) | Pulido: cascada por fila, el contenido se asienta al abrir, pulsación en filas, blur 6 px y ninguno en "mínimo", isla con rebote propio |

## Fases (riesgo primero; cada una: tests en la nube → Linux en vivo donde aplique → `check.cmd` en el PC al final)

| # | Fase | Verificación |
|---|---|---|
| 1 | **Isla Dinámica**: `DisplayMode::Island`; `closedIsland` (píldora flotante, radio completo, 7 px bajo el borde, se hincha al pasar, rebota al salir); panel abierto con esquinas redondas y flotando; `notchItems` valen para la isla; espejos en píldora; driver: isla = fija | tests de `layout` (silueta cerrada y abierta), `mirror::coverage` (píldora), `check.cmd` |
| 2 | **Previews**: `ShapePreview` (SVG con la silueta real, animado con muelles al pasar y al pulsar; estático con movimiento reducido) en Ajustes › Gota y en el setup; tres tarjetas: Gota, Notch, Isla | `tsc`, vitest; Linux en vivo (capturas) |
| 3 | **Accesibilidad** (página nueva, sección "Tu PC"; el Movimiento se muda; Apariencia enlaza): tamaño del texto (Como Windows / 100 / 115 / 130 / 150 %); Aumentar contraste; Reducir transparencia; cada uno con "Seguir a Windows"; estado de agente con forma además de color; anillo de foco en el panel; `forced-color-adjust` en la gota | tests de config (`AccessibilityConfig` por defecto, saneado); `keys.test`; Linux en vivo con 130 % y contraste |
| 4 | **Gota/isla clara** (`appearance.dropTone`: Oscura / Clara / Según el tema) y **acento de Windows** (`appearance.accent`: Windows / ASTRA) | capturas en Linux (tono claro); `UISettings` en el PC |
| 5 | **Notch/isla: tiempo y batería** (`NotchItem::Weather`, `NotchItem::Battery` — batería solo en portátiles) | test de `notchActivity`; Linux en vivo |
| 6 | **Movimiento**: cascada en listas (notificaciones, archivos, paleta, novedades), contenido que se asienta al abrir, pulsación en filas, blur 6 px y sin blur en "mínimo"/reducido, isla con muelle propio, pasos del setup con la misma curva, `data-preset` en la raíz | revisión de cada CSS; Linux en vivo con grabación de fotogramas |
| 7 | **Catalán** (`locales/ca-ES.json`, 1502 frases) + `BUNDLED` + recomendación + tests de paridad para los tres | `cargo test` (paridad), `keys.test`; Linux con `ca-ES` |
| 8 | **0.3.0-beta.4**: novedades es/en/ca, QA, ADR 0020, M2, versión; `check.cmd` en el PC; aviso a Jose para `publish.cmd` | `release_checks`; `check.log` RESULT OK |

## Decisiones

| # | Decisión | Elegido | Por qué |
|---|---|---|---|
| J-1 | La isla | Una píldora negra de 168 × 30 px (más ancha con actividad), **7 px bajo el borde**, centrada en su pantalla (las mismas opciones de pantalla que el notch); se hincha al pasar el ratón; al pulsar se abre en un panel flotante con las cuatro esquinas a 30 px. Sin "dividirse" en dos píldoras | Es el Dynamic Island tal cual se ve (sin cámara que rodear); dividirse para dos actividades sería inventar más de lo pedido |
| J-2 | La separación de la gota (Ajustes › Gota) | No afecta a la isla (su hueco es fijo, 7 px) | La isla es una forma, no una gota separada del borde |
| J-3 | Dónde vive la accesibilidad | Página **Accesibilidad** en "Tu PC"; el Movimiento se muda entero; Apariencia deja una línea con enlace | Elegido por Jose; un ajuste vive en un solo sitio |
| J-4 | Tamaño del texto | `zoom` del contenido del panel (no del notch cerrado), de Ajustes y del setup; "Como Windows" lee `TextScaleFactor` (100–225 %) y lo acota a 150 % en el panel | La página escala de verdad (texto, botones, bordes) sin reescribir cada vista; el notch cerrado tiene 28 px y no cabe más |
| J-5 | Seguir a Windows | Tres interruptores (texto, contraste, transparencia) **encendidos de serie**: el ajuste de Windows manda si el propio está en "normal" | Un usuario que configuró Windows no debería configurar ASTRA otra vez |
| J-6 | Contraste alto de Windows | En la gota, `forced-color-adjust: none` + nuestro modo de contraste (ya es negro sobre blanco); en Ajustes/setup, los colores del sistema (`forced-colors`) | La gota con colores del sistema sería texto negro sobre gota negra |
| J-7 | Gota clara | `#f2f2f5` con texto `rgba(0,0,0,α)` y trazo oscuro; "Según el tema" sigue al tema de ASTRA | Lo que hace la isla de Apple en claro: no existe; lo que hace macOS con sus paneles: sí |
| J-8 | Acento | "Windows" (de serie) o "ASTRA" (el azul actual); la música sigue usando el color de la carátula | Como las apps del sistema |
| J-9 | Catalán | Variedad central, tratamiento de "tu" como el español actual, mismas claves y marcadores; `ca-ES-valencia` cae en `ca-ES` | Jose revisa después |
| J-10 | Versión | 0.3.0-beta.4 | beta.3 publicada |

## Siempre / Nunca

- Siempre: cada forma nueva pasa por `shapePath` (una sola silueta); cada ajuste nuevo en los tres catálogos y en `keys.test`; movimiento reducido respetado por cada animación nueva; rendimiento antes que efecto (nada que anime `width`/`height`/`filter` en bucle).
- Nunca: una API de Windows sin comprobar en `windows` 0.62; un segundo escritor del estilo de la ventana; textos fuera de los catálogos.

## Progreso

| Fase | Estado | Commit |
|---|---|---|
| 1 Isla | ✅ | 63927a8 |
| 2 Previews | ✅ | 63927a8 |
| 3 Accesibilidad | ✅ | 80326f3 |
| 4 Gota clara + acento | ✅ (en la misma pasada que la 3: la tokenización de la paleta sirve a las dos) | 80326f3 |
| 5 Tiempo y batería | ✅ | 1ae0b00 |
| 6 Movimiento | ✅ | ffdb229 |
| 7 Catalán | ✅ | e30f6b0 |
| 8 0.3.0-beta.4 | ✅ versión, novedades, docs; `check.cmd` en el PC sobre cea8f9b: **RESULT: OK** (npm ci, tsc, 150 tests de UI, fmt, clippy 1.99, 263 tests de Rust, `tauri build` 162 s, relé presente) | cea8f9b |

## Registro de ejecución (30 oct 2026)

- **Desviaciones del plan**: las fases 3 y 4 se hicieron juntas (el contraste necesitaba la paleta tokenizada que la gota clara también necesitaba). El tiempo y la batería van **apagados de serie** (como el reloj): un elemento que siempre tiene algo que enseñar dejaría el notch ocupado para quien no lo pidió; se encienden en Ajustes › Gota. El tamaño del texto hace crecer las ventanas de Ajustes y del setup (no estaba en el plan: al 150 % una ventana de 920 px no daba para una fila con cinco opciones); con poco sitio las filas con segmentado se apilan (`@container`). `SystemLook` lleva también el tema de las apps de Windows (`light_theme`) para que "Según el tema" valga en los espejos que pinta Rust.
- **Decisiones nuevas**: J-11 el contraste del panel es un multiplicador de alfa (`--ct`, `--cl`) y no una paleta aparte: una regla, 215 colores; J-12 el foco del panel es un anillo único para todo control (`:focus-visible`), 3 px con contraste; J-13 las formas de estado son máscaras SVG en variables (`--shape-*`) compartidas por el panel y el notch; J-14 el acento de Windows se lee de `UIColorType::Accent` y el texto sobre él se decide por luminancia (un acento amarillo lleva texto negro).
- **Verificación**: nube: `cargo fmt`, `clippy` (Linux y Windows 1.99) limpios, `cargo test --workspace` 281, `tsc`, vitest 150, `npm run build`; Linux en vivo con capturas (QA.md › Ronda de ADR 0020); PC de Jose (30 oct, 02:05): `sync.cmd` → HEAD cea8f9b y push a GitHub; `check.cmd` RESULT: OK (263 tests de Rust en Windows, clippy 1.99, `tauri build`). Pendiente de Jose: `tools\release\publish.cmd` (teclea él la contraseña de la clave).
- **Fuera de esta ronda**: dividir la isla en dos actividades; escalar el notch cerrado; texto de Windows por encima del 150 % en el panel; Linux sin "aspecto del sistema" (valores por defecto).
