# ADR 0001 — Repositorio nuevo

- Estado: aceptada (2026-10-05)
- Contexto: ASTRA tiene que resolver con cuidado problemas reales de Windows (ventana que no roba el foco, *click-through*, relé de hooks de Claude Code) y necesita su propia arquitectura desde el principio.
- Decisión: repositorio propio.
- Consecuencias: arquitectura propia desde el primer commit; hay que ensamblar el arranque de Tauri (poco código). Detalle en `ASTRA_ARCHITECTURE.md` §3–4.
