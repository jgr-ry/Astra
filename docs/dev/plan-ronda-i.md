# Plan — decimocuarta ronda (ronda I): la franja que se queda los clics, revisión y 0.3.0-beta.3

> Estado: **ejecutado** (18 oct 2026); publicación de beta.3 pendiente de Jose. Jose: "Algunos usuarios reportan bugs […] como que no puedes minimizar o cerrar pestañas de tu ordenador. Como si la app se robase todo el espacio en pantalla. Intenta arreglar eso y busca bugs y arréglalos." Al preguntarle: los que se quejan **usan el notch** (de la gota solo una queja), y pasa **con todas las apps prácticamente**; la 0.3.0-beta.2 está publicada.

## Investigado (17–18 oct 2026)

| Pieza | Qué hay | Consecuencia |
|---|---|---|
| La ventana de la gota | Abarca **todo el ancho del monitor y 480 px de alto**; es click-through por el estilo `WS_EX_TRANSPARENT\|WS_EX_LAYERED`, que el hilo de la gota quita cuando el puntero está sobre la forma dibujada y pone cuando no. Mientras no es click-through, **toda la franja** coge los clics, no solo la forma | Cualquier estado en que la ventana se quede sólida con el puntero fuera de la forma es exactamente lo que cuentan los usuarios: pestañas, minimizar, cerrar… de cualquier app |
| Dos hilos escribían el estilo | El hilo de la gota (click-through) y el de la UI (`set_focusable` al escribir en el chat o la paleta), cada uno leyendo el estilo, cambiando sus bits y escribiéndolo entero. Una escritura con lectura vieja pisa la del otro. Y `SetWindowLongPtr` desde otro hilo **espera a que el hilo de la ventana atienda `WM_STYLECHANGING`**, así que un cerrojo alrededor de ambos (lo que había en el árbol de trabajo del día 17) se habría interbloqueado | Un solo escritor (el hilo de la gota); la UI solo pide (`WANT_FOCUSABLE`); y el estilo se **comprueba en cada tick** y se corrige si no es el pedido, sea cual sea la causa (QA 156) |
| En modo notch dura más | La gota se oculta a los 0,7 s de irse el puntero y al ocultarse vuelve a click-through; el notch está siempre a la vista, así que un estilo mal puesto no se corrige hasta que el puntero entra y sale del notch | Encaja con "sobre todo los del notch" |
| Pulsación empezada en otra app | `dragging = botón pulsado && cerca del borde` hacía sólida la franja durante **cualquier** pulsación cerca del borde (clic en una pestaña, arrastre de ventana). Las apps que no capturan el ratón (Firefox, barras de título propias) perdían el `mouseup`: pestaña que no se cierra, botón que no actúa | Una pulsación que empezó con la ventana transparente es de la app, suelta incluida (QA 157); un archivo arrastrado desde abajo sigue encontrando la gota |
| La gota sigue al puntero | Al llegar al borde superior la gota está **siempre** debajo del puntero: un clic a ≤ 14 px del borde (lanzar el ratón arriba y hacer clic en una pestaña, ley de Fitts) abría la gota en vez de la pestaña | Sobre una ventana cuyo marco llega al borde (maximizada, anclada arriba) la gota cerrada solo toma el clic tras **posarse** 260 ms (ADR 0019); el clic rápido es de la pestaña (QA 158) |
| Novedades `pinned` | Tras cada actualización (todos los usuarios de beta.1 y beta.2) el panel de novedades se abría **anclado**: ni temporizador ni clic fuera lo cerraban, solo su botón. En modo notch, 520 px sobre las pestañas del centro | Es `stay`: un clic fuera lo cierra y cuenta como leído (QA 159) |
| Chat que "se queda" | `stay` con solo tener conversación (que se conserva horas): el panel abierto en el chat no se cerraba solo nunca | Se queda mientras escribes, mientras llega la respuesta y 90 s después; tope de 3 min para cualquier `stay` (QA 161) |
| Escalas distintas | Al pasar la ventana a un monitor con otra escala, tao la redimensiona al recibir `WM_DPICHANGED` (conserva el tamaño lógico) sobre un tamaño que ya era físico: ventana al doble (o a dos tercios) | Se vuelve a poner el rectángulo pedido tras tao (QA 165); la forma dibujada para el emplazamiento anterior no se aplica al nuevo (QA 166) |
| Barra de tareas arriba | La ventana y el notch se dibujaban sobre la barra (el botón Inicio en el centro de Windows 11) | La gota cuelga del borde del área de trabajo (QA 167) |
| Página muerta | Si el renderer cae o un script se cuelga, la última forma reportada seguía cogiendo clics; un `throw` en un tick del bucle de fotogramas lo paraba para siempre | Latido cada 2 s; a los 12 s de silencio la forma no coge nada; a los 150 s se recarga (QA 168); el bucle sobrevive a un tick que falla |
| Revisión por áreas (3 revisores: ventana/clics, panel UI, servicios) | 9 + 9 + 8 hallazgos; sostenidos tras leerlos en el código 7 + 8 + 7 (QA 169–187); descartados: ProcessFailed de WebView2 (lo cubre el latido), `zenity` en Linux | Corregidos en esta ronda |

## Fases (riesgo primero; cada una: tests en la nube → `check.cmd` en el PC)

| # | Fase | Verificación |
|---|---|---|
| 1 | **La franja**: un solo escritor del estilo, comprobación por tick, pulsación de la app es de la app, reposo sobre ventanas al borde, el panel que se encoge no coge nada, forma por emplazamiento, `expanded` por página, ventana visible a espaldas del driver, ajustes sin bloquear (`try_lock`), relayout | `verdict()` puro con 9 tests; `edge_top`; `check.cmd` |
| 2 | **Panel UI**: novedades `stay` y leídas al cerrar, chat `recent`/`typing`, paleta se cierra al perder el foco, `onFocus` del chat fuera, orejas fuera de la forma al flotar, tarjetas de agente no cierran una pregunta pendiente, diff cerrado con el panel, latido, bucle de fotogramas | vitest 136 (presence `stayAtMost`, router `fileArrived`, chat `recent`) |
| 3 | **Servicios**: WebView2 ausente y carpeta de datos imposible con aviso; aceptación que no se guarda; setup que no abre → aviso y salir; `open_settings` y `settings_set` tras el aviso; libro de avisos (sustitución mientras es joven); actualizaciones (reintento solo si fue la red, progreso a 8 Hz, barrido fuera del hilo UI); `keep_autostart` solo si la copia registrada ya no existe; chat `start` sin carrera; Ajustes cabe en pantallas pequeñas | tests de Rust 276; clippy Linux y Windows 1.99 |
| 4 | **0.3.0-beta.3**: novedades es/en, QA, ADR 0019, M2, versión, `check.cmd` en el PC, aviso a Jose para `publish.cmd` | `release_checks`; `check.log` RESULT OK |

## Decisiones

| # | Decisión | Elegido | Por qué |
|---|---|---|---|
| I-1 | Quién escribe el estilo de la ventana | Solo el hilo de la gota; la UI deja su deseo en un atómico; el hilo comprueba el estilo en cada tick | Sin segundo escritor no hay escritura perdida; sin cerrojo compartido no hay interbloqueo con `WM_STYLECHANGING`; la comprobación cura cualquier otra causa en ≤ 50 ms |
| I-2 | De quién es una pulsación | De quien tenía la ventana debajo cuando bajó el botón: si ASTRA era transparente, de la app (suelta incluida); si era sólida, de ASTRA. Un "tap" solo cuenta si la ventana era sólida al bajar el botón | Nunca una pulsación partida entre dos apps; nunca una pestaña que no se cierra |
| I-3 | La gota cerrada sobre una ventana que llega al borde | Toma el clic solo tras posarse 260 ms (±5 px); el notch y el panel abierto no esperan (no se mueven y se ven) | Lanzar el ratón arriba y hacer clic es querer la pestaña; posarse y ver hincharse la gota es querer la gota. El notch tapa lo que tapa: por diseño |
| I-4 | Notch sobre pestañas | Sin cambio: el notch cubre 184 × 36 px del centro superior; lo que queda debajo no se puede pulsar (como un notch de verdad) | Documentado en QA › Límites; la alternativa (gota) existe |
| I-5 | Novedades | `stay` (sin temporizador, se cierra con un clic fuera y cuenta como leído) | Un panel anclado sobre las pestañas de todos tras cada actualización era parte de la queja |
| I-6 | Página silenciosa | 12 s sin latido → su forma no coge clics; 150 s → recarga (una vez cada 2 min como mucho) | Un renderer caído no debe quedarse con clics; un motor que estrangula temporizadores (ocluido minutos) despierta cada minuto y no está muerto |
| I-7 | Libro de avisos: sustitución | Una nueva del mismo app y título **mientras la anterior es joven (< 30 s)** la sustituye, esté ya conservada o no; pasada esa edad, es otro mensaje | El propio centro de Windows enseña solo la última de un chat; sin esto se apilaban duplicados |
| I-8 | Versión | 0.3.0-beta.3 | beta.2 está publicada (Jose) |

## Siempre / Nunca

- Siempre: cada defecto con su test o su comprobación; nada que no se haya leído en el código (tao 0.37 `window_state.rs` incluido); textos en español e inglés.
- Nunca: funciones nuevas que no pidió nadie; un segundo escritor del estilo de la ventana; un cerrojo tomado alrededor de una llamada que espera al hilo de la UI; escribir la contraseña de Jose.

## Registro de ejecución

| Fase | Estado | Commit |
|---|---|---|
| 1 | hecho (9 tests de `verdict`, `edge_top`) | `fe0d302` |
| 2 | hecho (vitest 136) | `fe0d302` |
| 3 | hecho (276 tests de Rust) | `fe0d302` |
| 4 | novedades, QA, ADR 0019, M2, versión 0.3.0-beta.3; `check.cmd` en el PC **RESULT: OK** (tsc, vitest, fmt, clippy, tests, build 142 s); publicación pendiente de Jose (`publish.cmd` + su contraseña) | `fe0d302` |

- Nube: `cargo fmt`, `clippy -D warnings` (Linux y Windows 1.99), 276 tests de Rust, `tsc`, 136 de vitest, `npm run build`.
- El árbol de trabajo del 17 de octubre (sin confirmar, de una sesión que se cortó) se revisó entero antes de seguir: se conservó casi todo; se quitó el cerrojo `EXSTYLE` (interbloqueo), se corrigió la regla "pulsación empezada arriba" (anunciada pero no implementada; su test era vacuo) y el reinicio de la página pasó de 12 s a 150 s.
- Sin prueba en vivo en Windows de la franja (la causa es una carrera y un estilo perdido; no se reproduce a voluntad): la regla está en `verdict()` con tests puros, la comprobación por tick es incondicional y la beta.3 instalada en el PC de Jose (notch) será la prueba real.
