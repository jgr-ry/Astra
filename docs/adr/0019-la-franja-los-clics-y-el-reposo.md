# ADR 0019 — Ronda I: la franja que se quedaba los clics, de quién es una pulsación y el reposo sobre ventanas al borde

- Estado: aceptada (18 oct 2026). Plan y registro: [`docs/dev/plan-ronda-i.md`](../dev/plan-ronda-i.md).
- Contexto: con la beta.2 repartida, usuarios (sobre todo del notch) reportaron que ASTRA "se queda la pantalla": no podían cerrar pestañas ni minimizar ventanas, con cualquier app.

## Lo que pasaba

La ventana de la gota abarca todo el ancho del monitor y 480 px de alto (ADR 0004): la gota se mueve *dentro* de ella. Deja pasar el ratón por el estilo `WS_EX_TRANSPARENT|WS_EX_LAYERED`, que el hilo de la gota quita cuando el puntero está sobre la forma dibujada y pone cuando no. Mientras no lo tiene, **toda la franja** coge los clics, no solo la forma. Tres cosas la dejaban sólida sin que el usuario tuviera nada debajo del puntero:

1. **Dos escritores del estilo.** El hilo de la gota (click-through) y el de la UI (`set_focusable`, al escribir en el chat o la paleta) leían el estilo, cambiaban sus bits y lo escribían entero; una escritura con lectura vieja pisaba la otra. En modo gota la ventana se oculta a los 0,7 s de irse el puntero y al ocultarse vuelve a click-through; el notch está siempre a la vista, así que un estilo mal puesto duraba hasta que el puntero entrara y saliera de él. De ahí "sobre todo los del notch" y "con todas las apps".
2. **Cualquier pulsación cerca del borde** (`dragging = botón pulsado && a < 96 px del borde`, pensado para los archivos arrastrados desde el Explorador) hacía sólida la franja mientras durara. Las apps que no capturan el ratón al pulsar perdían la suelta: una pestaña que no se cierra, un botón que no actúa.
3. **La gota sigue al puntero**: al llegar al borde está siempre debajo de él, y un clic a ≤ 14 px (lanzar el ratón arriba y pulsar una pestaña de un navegador maximizado) abría la gota en vez de la pestaña.

Y tras cada actualización, el panel de novedades se abría **anclado** sobre el centro de la pantalla: ni temporizador ni clic fuera lo cerraban.

## Decisiones

- **Un solo escritor.** El estilo de la ventana lo escribe únicamente el hilo de la gota. La UI deja su deseo (que la ventana pueda tomar el teclado) en un atómico, y el hilo lo aplica en su siguiente tick junto con el click-through. No hay cerrojo compartido: `SetWindowLongPtr` desde otro hilo espera a que el hilo de la ventana atienda `WM_STYLECHANGING`, y un cerrojo tomado alrededor de ambos lados se habría interbloqueado en cuanto el hilo de la UI lo esperase.
- **Comprobar, no confiar.** En cada tick el hilo lee el estilo y lo corrige si no es el pedido, sea cual sea la causa (otro escritor, el toolkit, una ventana recreada). Un estilo mal puesto dura como mucho un tick (8 ms con el puntero cerca, 50 ms lejos). El bucle del driver sobrevive a un pánico dejando pasar el ratón; una ventana que Windows tiene visible y el driver no, se oculta.
- **Una pulsación es de quien tenía la ventana debajo al bajar el botón.** Si ASTRA era transparente, la pulsación es de la app, suelta incluida, mueva lo que mueva el puntero mientras tanto; si era sólida, es de ASTRA (el panel puede arrastrar y seleccionar). Un "tap" solo cuenta si la ventana era sólida al bajar el botón: nunca una pulsación partida entre dos apps. Un archivo arrastrado desde abajo sigue haciendo sólida la gota mientras pasa por encima (el arrastre OLE busca ventanas, y una transparente no existe para él).
- **Reposo sobre ventanas que llegan al borde.** Si bajo el puntero hay una ventana cuyo marco toca el borde superior (maximizada, anclada arriba, sin borde; nunca el escritorio), la gota cerrada toma el clic solo cuando el puntero se ha posado en ella 260 ms (±5 px): para entonces la gota se ha hinchado y se ve. Un clic al llegar es de la pestaña. El notch (no se mueve) y el panel abierto (se ve) no esperan. Los botones de la barra de título siguen siendo siempre de su ventana (ADR 0008).
- **Lo que se encoge no coge nada.** 400 ms tras cerrarse el panel, la forma reportada (el panel encogiéndose) no toma el ratón: un clic en esa huella llega a la app y no reabre el panel.
- **Cada forma dice para qué emplazamiento se dibujó.** Al cambiar la ventana de monitor o de escala, la forma anterior no vale (vale como latido). Tras `WM_DPICHANGED`, el rectángulo pedido se vuelve a poner después de que tao haya hecho lo suyo (ventana al doble en un portátil al 150 % junto a un monitor al 100 %).
- **Página que calla.** La página repite su forma cada 2 s. A los 12 s de silencio su forma no coge nada; a los 150 s se recarga. Lejos del minuto en que un motor que estrangula temporizadores (página ocluida minutos) despierta.
- **Novedades sin anclar**: se cierran con un clic fuera y cuentan como leídas. El chat retiene el panel mientras se escribe, mientras llega la respuesta y 90 s después, nunca por tener historial; cualquier `stay` dura 3 min como mucho sin el puntero (el usuario se fue por teclado).

## Lo que no cambia

- El notch cubre 184 × 36 px del centro superior y lo que queda debajo no se puede pulsar, como con un notch de verdad (`QA.md` › Límites). Quien lo prefiera tiene la gota.
- La zona de clic de la gota cerrada (Ajustes › Gota: 6/14/22 px) sigue decidiendo hasta dónde baja la gota sobre una ventana cualquiera.

## Fuera

- Engancharse a `ProcessFailed` de WebView2 (lo cubre el latido); el soporte de Linux no cambia.
