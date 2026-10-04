# ADR 0001 — Repositorio nuevo y portado selectivo desde Coucou

- Estado: aceptada (2026-10-05)
- Contexto: Coucou (MIT) resuelve problemas reales de Windows, pero más de la mitad de su código es su producto (Mochi, integraciones, macOS/iOS) y su `LICENSE-ASSETS.md` prohíbe reutilizar nombre, personaje, iconos y sonidos.
- Decisión: repositorio propio; se adaptan módulos concretos con atribución (cabecera en cada archivo + `THIRD_PARTY_NOTICES.md`).
- Consecuencias: arquitectura propia desde el primer commit; hay que reensamblar el arranque de Tauri (poco código). Detalle en `ASTRA_ARCHITECTURE.md` §3–4.
