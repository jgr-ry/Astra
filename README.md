# ASTRA

Una capa inteligente para Windows (y Linux en beta). *No mostrar información: hacer que la información aparezca.*

> Estado: **M2** — gota o notch en el borde superior con música, agentes de código (Claude Code, Codex, Cursor), chat con la IA que elijas, integraciones, automatizaciones y Ajustes completos (ver [`docs/dev/M2.md`](docs/dev/M2.md)). Arquitectura en [`ASTRA_ARCHITECTURE.md`](ASTRA_ARCHITECTURE.md); decisiones en [`docs/adr/`](docs/adr/).

## Requisitos

- **Windows 11**: Rust (toolchain MSVC) · Node 20+ · Visual Studio Build Tools con "Desarrollo para el escritorio con C++" · WebView2 (incluido en Windows 11).
- **Linux (beta)**: Rust · Node 20+ · `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libdbus-1-dev libxdo-dev`. Opcional: `libgtk-layer-shell0` (notch como capa en Wayland). Qué funciona y qué no: [`docs/adr/0009-linux-beta.md`](docs/adr/0009-linux-beta.md).

## Desarrollo

```powershell
npm install
npm run tauri dev        # app con recarga en caliente
npm run dev              # solo la UI en el navegador (sin Rust): para iterar el aspecto
npm test                 # tests de la UI (vitest)
cargo test --workspace   # tests de Rust
npm run tauri build -- --config crates/astra-app/bundle/windows.json   # instalador NSIS
npm run tauri build -- --config crates/astra-app/bundle/linux.json     # AppImage, .deb y .rpm
```

Los instaladores de las dos plataformas también salen de GitHub Actions (`Installers`, al publicar una etiqueta `v*` o a mano).

Atajos en `tools/dev/` (doble clic): `check.cmd` (formato, lint, tests y build de release → `.astra-dev\check.log`), `run.cmd` (lanza el build de release), `sync.cmd` (publica en GitHub).

## Estructura

```text
crates/astra-core       config versionada, event bus, estado, i18n, física y colocación del Bubble (sin Tauri ni Win32)
crates/astra-platform   Win32 (y Linux: X11, D-Bus, /sys): monitores, DPI, ventanas, cursor, pantalla completa, música, energía, secretos
crates/astra-hook       relé de los agentes de código (Claude Code, Codex, Cursor)
crates/astra-app        binario astra (Tauri 2): arranque, bandeja, ventana surface (host.rs), driver del Bubble, servicios
ui/src/shared           bridge IPC, i18n, tema, motion (muelles + bucle de frames), tokens
ui/src/bodies/bubble    máquina de presencia, layout y render del Bubble (SolidJS)
locales/                textos (compartidos por Rust y TS)
```

## Datos

Todo en `%LOCALAPPDATA%\ASTRA\` (Windows) o `~/.local/share/astra/` (Linux): `config`, `state`, `logs`. Claves en el almacén de secretos del sistema. Sin cuenta, sin nube, sin telemetría.

## Licencias

Partes adaptadas de [Coucou](https://github.com/Louis-CFM/coucou) (MIT) — ver [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
