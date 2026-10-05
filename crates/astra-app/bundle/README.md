# Bundle configs

Passed to `tauri build --config` only when making installers (see
`.github/workflows/release.yml`), so day-to-day `cargo` builds never need the
release relay binary to exist:

- `windows.json` — NSIS installer, with `astra-hook.exe` next to `astra.exe`.
- `linux.json` — AppImage, `.deb` and `.rpm` (beta), with `astra-hook` among the
  app's resources. gtk-layer-shell is recommended, not required: without it the
  notch is a regular always-on-top window.
