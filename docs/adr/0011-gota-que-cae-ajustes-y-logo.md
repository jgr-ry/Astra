# ADR 0011 — La gota cae hacia el puntero, Ajustes ordenados, ventanas de app y logo

- Estado: aceptada (5 oct 2026).
- Contexto: Jose pide que la gota sea al revés (cuanto más arriba, más grande; debería ser al contrario), que caiga como una gota al acercarse y se recoja al subir al borde, y que se mueva más fluida; que el clic derecho no saque el menú del navegador; un logo del espacio, minimalista; arreglar el modo claro y los colores; y que Ajustes esté bien organizado, sin cosas repetidas ni fuera de sitio.

## La gota cae hacia el puntero

- `emergence(depth)` (ui/src/bodies/bubble/layout.ts, `FALL`): al entrar por abajo en la zona (64 px) la gota sale y **cae hacia el puntero**; es más larga un poco por encima de la mitad (estira el cuello, `e ≈ 1,12`) y, al seguir subiendo hasta el borde, **se recoge** en una gotita (`e ≈ 0,52`) que marca dónde hacer clic. Fuera de la zona vuelve a entrar en el borde con un muelle rápido.
- Bajo el puntero en el borde (*hover*) la gotita solo se hincha un poco (`+0,06` y radio 13): sin saltos entre "cerca" y "encima", que antes cambiaban `e` de 0,8 a 1 y hacían temblar la gota.
- Muelle nuevo `fall` (respuesta 0,36 s, amortiguación 0,64) mientras sigue al puntero: líquido pero sin bamboleo a cada movimiento. Al abrirse sigue el `drip`.
- La separación del borde llega entera en cuanto la gota ha salido (`smooth(e / RISE)`), en vez de crecer y encoger con ella.
- Fluidez: el primer fotograma tras una pausa avanza un fotograma (antes 0: tirón al empezar); `surface_set_shape` deja el hilo principal (comando `async`); Rust manda el puntero a la página como mucho cada 15 ms (~66 Hz), siempre la última posición.

## Ventanas de app, no páginas web

- Clic derecho: sin el menú del navegador ("Guardar como", "Imprimir", "Atrás") en la gota ni en Ajustes; los campos de texto y el texto seleccionado conservan el suyo (copiar, pegar).
- Sin atajos del navegador: Ctrl+P/S/F/G/R/U/J/H/O/N/T/W, F3/F5/F7, Alt+←/→, zoom con Ctrl (+, −, 0, rueda). Copiar, pegar, cortar, deshacer y seleccionar todo siguen.

## Ajustes: cada cosa en un sitio

| Antes | Ahora |
|---|---|
| General: idioma, inicio, **No molestar, Ocultar en pantalla completa**, salir | General: idioma, inicio, salir |
| Apariencia (solo el tema) + Movimiento (dos opciones) | **Apariencia**: tema y movimiento juntos |
| Avisos | **Avisos y silencio**: No molestar y silencio de Windows; pantalla completa (ocultar y modo juego); agentes; sonidos; notificaciones de Windows |
| Multimedia: solo repetía el interruptor de Funciones | Fuera (el interruptor vive en Funciones, el atajo en Teclado) |
| Atajos de teclado + Portapapeles (repetía el interruptor de Funciones) | **Teclado y portapapeles**: atajos y borrar el historial |
| Sistema: modo juego + batería | **Batería** (solo en portátiles; el modo juego está en Avisos y silencio) |
| Plugins: "próximamente" | Fuera hasta que existan |

- Los interruptores generales de cada parte están **solo en Funciones**; las páginas avisan si su parte está apagada y la encienden con un botón.
- Barra lateral con secciones: (General, Funciones) · **La gota** · **Herramientas** · **Tu PC**; Acerca de abajo. En la búsqueda no salen los títulos de sección.
- Enlaces antiguos (`motion`, `media`, `clipboard`, `plugins`) abren su nuevo sitio.

## Modo claro y colores

- La ventana de Ajustes toma el tema elegido (`set_theme`), así Mica y la barra de título coinciden con la página; antes seguían a Windows y con "Claro" sobre un Windows oscuro se veía turbio.
- Desplegables: las opciones tienen fondo y color propios del tema (antes: texto blanco sobre la lista blanca de Windows).
- Iconos de la barra lateral recoloreados para que no se repitan dentro de una sección y se vean en claro y en oscuro (la Gota era negra sobre negro); Batería tiene icono de batería.

## Logo

- "Estrella en órbita" (elegido por Jose entre tres): estrella de cuatro puntas blanca con un anillo de órbita y un planeta, sobre un cuadrado redondeado de cielo nocturno. Fuente: `docs/brand/astra-logo.svg`; iconos generados con `tauri icon` (`crates/astra-app/icons`); también en Ajustes › Acerca de. Diseño propio, sin recursos de terceros.
