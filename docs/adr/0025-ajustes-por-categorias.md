# ADR 0025 — Ajustes por categorías, con atrás y adelante

## Contexto

Ajustes tenía 25 páginas seguidas en el lateral, listas de hasta 59 filas y un
botón «‹ Atrás» que flotaba dentro de la página y tapaba lo que había debajo.
No había forma de volver adelante.

## Decisión

- **Categorías** (`CATEGORIES` en `ui/src/settings/meta.ts`): 11, sin scroll.
  Cada página está en una sola, y las de una categoría son pestañas arriba. Los
  identificadores de las páginas no cambian: enlaces, buscador y avisos siguen
  igual.
- **Barra fija** encima de lo que se desplaza, nunca sobre ello, con ‹ y ›
  siempre visibles. El historial (`history.ts`) guarda la página y su altura.
- **Listas largas plegadas** (`fold` en `Group`), con cuántas cosas hay en uso.
  El buscador las abre. Lo que se abre se recuerda mientras Ajustes está abierto.
- **Inicio** se queda con forma, modo, tema y nueve interruptores.

## Consecuencias

Una página nueva tiene que entrar en una categoría (lo comprueba
`search.test.ts`). Una lista larga nueva debería usar `fold`.
