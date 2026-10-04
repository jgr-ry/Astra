# ASTRA

Una capa inteligente para Windows. *No mostrar información: hacer que la información aparezca.*

> Estado: **M1 — Bubble vertical slice**: una gota negra que sale del borde superior al acercar el ratón y se abre como un notch (ver [`docs/dev/M1.md`](docs/dev/M1.md)). Arquitectura completa en [`ASTRA_ARCHITECTURE.md`](ASTRA_ARCHITECTURE.md).

## Requisitos

Windows 11 · Rust (toolchain MSVC) · Node 20+ · Visual Studio Build Tools con "Desarrollo para el escritorio con C++" · WebView2 (incluido en Windows 11).

## Desarrollo

```powershell
npm install
npm run tauri dev        # app con recarga en caliente
npm run dev              # solo la UI en el navegador (sin Rust): para iterar el aspecto
npm test                 # tests de la UI (vitest)
cargo test --workspace   # tests de Rust
npm run tauri build      # instalador NSIS en target/release/bundle
```

Atajos en `tools/dev/` (doble clic): `check.cmd` (formato, lint, tests y build de release → `.astra-dev\check.log`), `run.cmd` (lanza el build de release), `sync.cmd` (publica en GitHub).

## Estructura

```text
crates/astra-core       config versionada, event bus, estado, i18n, física y colocación del Bubble (sin Tauri ni Win32)
crates/astra-platform   Win32: monitores, DPI, ventanas, cursor, vsync, pantalla completa, idioma
crates/astra-app        binario astra.exe (Tauri 2): arranque, bandeja, ventana surface, driver del Bubble
ui/src/shared           bridge IPC, i18n, tema, motion (muelles + bucle de frames), tokens
ui/src/bodies/bubble    máquina de presencia, layout y render del Bubble (SolidJS)
locales/                textos (compartidos por Rust y TS)
```

## Datos

Todo en `%LOCALAPPDATA%\ASTRA\` (`config\`, `state\`, `logs\`). Sin cuenta, sin nube, sin telemetría.

## Licencias

Partes adaptadas de [Coucou](https://github.com/Louis-CFM/coucou) (MIT) — ver [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
