# ADR 0003 — El Bubble es una gota negra en el borde superior

- Estado: aceptada (2026-10-05), decisión de producto de Jose. Sustituye la parte de ADR 0002 sobre bordes y esquinas.
- Contexto: la primera versión del Bubble se acoplaba a cualquier borde o esquina. La visión del producto es otra: una **gota de agua negra** que sale del borde superior de la pantalla al acercar el ratón y que, al hacer clic, se abre como el notch de Apple o la isla de Coucou. Todo es animación y continuidad.
- Decisión:
  1. El Bubble vive en el **borde superior** de un monitor. Su ancla es un punto `(x, top)`; por defecto, el centro del monitor principal.
  2. Se puede **arrastrar a lo largo del borde superior** (y al borde superior de otro monitor). Al soltarlo conserva su inercia y se asienta; cerca del centro, el centro lo atrae.
  3. La ventana `surface` cuelga del borde superior, centrada en el ancla (720×340 lógicos). El contenido nunca se recoloca mientras la ventana se mueve.
  4. El aspecto líquido es un filtro *goo* (desenfoque + umbral de alfa) sobre dos formas negras: un labio fino pegado al borde y la gota. Donde se tocan nace un cuello y unos filetes cóncavos. Ese mismo filtro da al panel abierto las "orejas" del notch.
  5. La gota **emerge de forma continua** según la proximidad del cursor (no es un estado binario), se hincha bajo el puntero, se estira si se tira de ella hacia abajo y, con un clic, se transforma en el panel (morph de un único objeto).
- Consecuencias: el modo Notch (fase 3) y el Bubble comparten casi todo el cuerpo; la diferencia será que el Notch está fijo en el centro y tiene presencia mínima permanente. El snap a bordes laterales y esquinas desaparece. Los filtros SVG solo se recalculan mientras algo se mueve.
