# ADR 0009 — Linux en beta (como Coucou) y builds de Windows y Linux en GitHub Actions

- Estado: aceptada (2026-10-05).
- Contexto: se piden builds para Windows y Linux. Linux no tiene una API de escritorio única y Wayland, a propósito, no deja a una app leer el puntero global ni colocar sus ventanas. Se elige "Beta como Coucou".

## Qué hace ASTRA en Linux

| | X11 | Wayland (KDE, wlroots, COSMIC) | Wayland en GNOME |
|---|---|---|---|
| Ventana | normal, siempre encima, en todos los escritorios | *layer-shell* anclada arriba (capa `top`: una app a pantalla completa la tapa) | por XWayland (GNOME no tiene layer-shell), arriba en el centro |
| Gota que sigue al ratón | sí (puntero por X11, `x11rb`) | no: solo Notch | no: solo Notch |
| Clic a través | región de entrada (XShape) | región de entrada = la forma dibujada | región de entrada |
| Puntero en la gota | Rust, como en Windows | eventos del ratón de la propia página | eventos de la página |
| Pantalla completa / modo juego | `_NET_ACTIVE_WINDOW` + `_NET_WM_STATE_FULLSCREEN` | no se puede saber | no se puede saber |

Además: música por MPRIS (D-Bus, la carátula solo si es un archivo local), claves en el Secret Service (GNOME Keyring, KWallet), batería y cargador en `/sys/class/power_supply`, ahorro por power-profiles-daemon, CPU y memoria en `/proc`, inicio con la sesión en `~/.config/autostart/astra.desktop`, idioma por `LANGUAGE`/`LC_*`/`LANG`, enlaces y carpetas con `xdg-open`, datos en `~/.local/share/astra` (0700). Los agentes hablan por `$XDG_RUNTIME_DIR/astra.sock` (0600), solo si esa carpeta es nuestra y privada; el relé comprueba lo mismo antes de conectar.

**No hay** (todavía): notificaciones del sistema, atajos globales, historial del portapapeles, traer la terminal de una sesión al frente. Ajustes los muestra apagados con el motivo, o no los muestra (notificaciones de Windows). Los textos que nombran Windows tienen su versión de Linux (`linux.*` en los catálogos).

gtk-layer-shell se carga en tiempo de ejecución: si no está, ASTRA arranca igual como ventana normal. `ASTRA_LAYER_SHELL=0` lo desactiva.

## Builds

1. `ci.yml`: Windows (como siempre) y Linux en Ubuntu 22.04 (clippy, tests, build de release sin paquetes).
2. `release.yml` (etiqueta `v*` o a mano): instalador NSIS en Windows; AppImage, `.deb` y `.rpm` en Linux. Con etiqueta van a una *release* en borrador.
3. Las configuraciones de paquete (`crates/astra-app/bundle/*.json`) solo se pasan con `tauri build --config`, así un `cargo build` normal no necesita el relé de release; meten `astra-hook` junto a ASTRA (Windows) o entre sus recursos (Linux).

## Consecuencias

- Todo lo de ventana de Linux vive en `crates/astra-app/src/host.rs`; el resto de plataforma, en `astra-platform/src/linux.rs` y los `imp` de cada módulo. Windows no cambia de comportamiento.
- Patrón de layer-shell, región de entrada y carpeta privada adaptado de Coucou (`platform/linux.rs`, MIT, © 2026 Louis Raillé).
