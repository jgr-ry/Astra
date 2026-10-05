# ADR 0005 — Modo Notch: el mismo cuerpo, en reposo arriba en el centro

- Estado: aceptada (2026-10-05). Desarrolla la consecuencia anunciada en ADR 0004.
- Contexto: el prompt maestro pide un `DisplayModeManager` con dos formas, Bubble y Notch. La gota (ADR 0004) solo existe mientras el ratón está arriba; el notch es para quien quiere ver siempre dónde está ASTRA, como el notch del Mac o la Dynamic Island, sin convertirlo en un panel de información.
- Decisión:
  1. **Un solo cuerpo.** El notch es el mismo contorno de `layout.ts` con otro estado cerrado (`closedNotch`): una pestaña negra de 168 × 28 px lógicos con orejas cóncavas (6 px) y esquinas de 12 px, centrada en el monitor principal. Abrirlo usa exactamente los mismos muelles y el mismo panel que la gota (`dropShape(..., notch)` con `o = 1` es idéntico al panel de la gota; hay test).
  2. **Física.** Sale del borde con `drip` (rebota: al pasarse se estira hacia abajo y se estrecha un poco). Bajo el puntero se hincha 9 px por lado y 3 hacia abajo con `drip`; un clic lo hunde un instante antes de abrirse. Sin seguimiento del cursor: el panel siempre se abre centrado en el notch.
  3. **Actividad en pequeño.** Cerrado, el notch muestra lo que pasa, sin texto: la carátula y un medidor de nivel en el color de la carátula mientras suena música; un indicador mientras Claude Code trabaja; un punto naranja cuando necesita respuesta; verde al terminar, rojo si falla. Con actividad se ensancha a 232 px. Las animaciones son solo `transform` (compositor) y se paran con el panel abierto, en pausa o con movimiento reducido.
  4. **Ventana.** En modo Notch la ventana `surface` vive en el monitor principal y está siempre mostrada (salvo con una app a pantalla completa delante y "ocultar en pantalla completa" activo). Mientras el ratón no está cerca del borde, el hilo del driver mira el cursor 20 veces por segundo (no 125) y la entrada *raw* del ratón está apagada: el notch en reposo no cuesta CPU.
- Consecuencias:
  - Cambiar de forma en Ajustes › Gota se aplica en vivo, sin reiniciar.
  - El notch tapa el centro de la barra de título de una ventana maximizada en el monitor principal; es la forma que el usuario elige, y la gota sigue siendo la opción por defecto.
