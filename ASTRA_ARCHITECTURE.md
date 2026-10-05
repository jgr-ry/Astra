# ASTRA — Arquitectura

> **Fase 0 · Investigación.** Documento vivo. Versión 0.1 — 5 de octubre de 2026.
> Base analizada: [`Louis-CFM/coucou`](https://github.com/Louis-CFM/coucou), commit `7fc0fd8` (rama principal).
> **Actualización (5 oct 2026):** M1 implementado y medido en Windows (ver `docs/dev/M1.md`). Decisión de producto posterior a este análisis: **el Bubble es una gota de agua negra que sigue al cursor por el borde superior de cualquier monitor** y se abre donde se hace clic, como un notch (ADR 0003 y ADR 0004); donde este documento habla de bordes laterales, esquinas o posición guardada, mandan los ADR.
>
> **Actualización (5 oct 2026, M2):** hechos y probados en Windows el modo Notch (ADR 0005), música (SMTC), Claude Code con relé y aprobaciones, chat con Claude, integraciones de Coucou, paleta de comandos con portapapeles, monitor del sistema y modo juego, automatizaciones CUANDO/SI/ENTONCES (`astra-core::automations`) y copias `.astra-backup` (`astra-core::backup`). Estado al día en `docs/dev/M2.md`. Lo que queda: plugins (fase 11) y probar los hooks con un Claude Code real.

---

## 0. Resumen ejecutivo

1. **Coucou es una buena base técnica pero un mal punto de partida estructural.** Su carpeta `windows/` (Tauri 2.12 + Rust + TypeScript sin framework, ~4.200 líneas de Rust y ~7.300 de TS) resuelve con mucho cuidado problemas reales de Windows: ventana transparente *always-on-top* que no roba el foco, *click-through* decidido en Rust en el mismo tick que la lectura del cursor, una franja invisible que despierta la isla con 0 % de CPU, un relé de hooks de Claude Code por *named pipe* que nunca bloquea a Claude Code, secretos en el Credential Manager y escritura segura de `~/.claude/settings.json`. Eso se reutiliza.
2. **El resto es producto de Coucou**: el personaje Mochi, su saludo, la coreografía de subida de archivos, los *pollers* de Stripe/Vercel/GitHub…, la app de macOS/iOS. Más de la mitad del código. Además, **la licencia de activos de Coucou prohíbe reutilizar el nombre, Mochi, el icono y los 28 sonidos** (ver §2.8). El código es MIT; la identidad no.
3. **Decisión propuesta: repositorio nuevo de ASTRA y portado selectivo de módulos concretos con atribución MIT**, no un *fork*. El *fork* arrastraría el histórico, el `identifier` `fr.louisraille.coucou`, rutas a los sonidos de macOS y un monolito de UI (`island.ts`, 900 líneas) que habría que desmontar igualmente.
4. **Arquitectura objetivo**: un proceso `astra.exe` cuyo **Core en Rust** (ciclo de vida, Event Bus, configuración versionada, permisos, logs, secretos, servicios) funciona sin ninguna ventana. Los eventos pasan por un **Presenter** (contexto → prioridad → relevancia) que produce *Actividades*; el **DisplayModeManager** entrega esas actividades al *cuerpo* activo (Bubble o Notch). La UI en TypeScript solo pinta, anima e interactúa. *Mismo cerebro, distinto cuerpo* queda garantizado por construcción: los cuerpos no reciben eventos crudos ni llaman a servicios directamente.
5. **Primer milestone (M1)**: esqueleto del Core mínimo + **Bubble** completo (oculto → peek → hover → expanded → drag con inercia → snap → persistencia, multimonitor y DPI), precedido de **tres spikes** que deciden lo que no se puede decidir sobre el papel: cómo mover la ventana durante el arrastre, cómo detectar la proximidad del cursor sin coste en reposo y qué material/blur es realmente posible.
6. **Limitaciones de Windows que condicionan el producto** (detalle en §6): leer las notificaciones de otras apps exige **identidad de paquete** (MSIX o paquete *sparse*) y permiso del usuario; el *blur* de lo que hay detrás de una ventana WebView2 **no** se consigue con `backdrop-filter`; no existe API del sistema para "descargas en curso"; los FPS de juegos requieren ETW con privilegios; nada se dibuja encima de un juego en pantalla completa exclusiva.

---

## 1. Alcance y método

| Qué | Cómo |
|---|---|
| Código leído | Todo `windows/src-tauri/src/*.rs`, `platform/windows.rs`, `hook/src/*`, `windows/src/core/*`, `island/fsm.ts`, partes clave de `island/island.ts`, `settings/main.ts`, configuración (`tauri.conf.json`, `capabilities`, `Cargo.toml`, `package.json`, `vite.config.ts`), CI de Windows, `README`, `CLAUDE.md`, `LICENSE`, `LICENSE-ASSETS.md`. |
| No analizado en profundidad | `NotchBuddy/` (Swift, macOS/iOS), `mochi/engine.ts`, `upload/*`, vistas concretas, `platform/linux.rs`: no aportan a ASTRA más allá de patrones ya vistos. |
| Comprobado ejecutando | `npm ci && tsc --noEmit` → **OK**. `cargo test -p coucou-hook` → **3/3 OK**. |
| No comprobado | Compilar o ejecutar la app de Windows. Desde el entorno de análisis (Linux) `cargo check --target x86_64-pc-windows-msvc` falla en `ring` porque necesita `lib.exe` de MSVC. **Toda compilación y prueba real de ASTRA debe hacerse en tu PC o en GitHub Actions `windows-latest`** (ver §11). |
| APIs de Windows | Contrastadas con Microsoft Learn y documentación de los crates; las que no he podido confirmar están marcadas **[verificar]**. |

---

## 2. Coucou: arquitectura actual

### 2.1 Mapa del repositorio

```text
coucou/
├── NotchBuddy/          App nativa macOS + iPhone + widgets (Swift). Fuente de verdad del producto Coucou.
│   └── Resources/sounds/   28 WAV — los usa también la versión Windows (vía vite.config.ts)
├── windows/             App Tauri 2 para Windows y Linux  ← lo relevante para ASTRA
│   ├── src-tauri/       Backend Rust (crate `coucou`)
│   ├── hook/            Relé `coucou-hook.exe` (crate binario, sin dependencias de Tauri)
│   ├── src/             Front-end TypeScript sin framework
│   ├── index.html       Ventana "island"
│   └── settings.html    Ventana "settings"
├── design/, docs/       Prototipo HTML, capturas, web de GitHub Pages
├── scripts/, tests/     Tests y scripts de la app Swift
└── LICENSE (MIT, código) + LICENSE-ASSETS.md (marca y arte: todos los derechos reservados)
```

Versiones bloqueadas: `tauri 2.12.0`, `wry 0.57`, `tao 0.37`, `webview2-com 0.39`, `tokio 1.53`, `keyring 3.6`, `windows 0.61` (propio) **y** `0.62` (transitivo de Tauri), `@tauri-apps/api 2.12`, `vite 6.4`, `typescript 5.9`.

### 2.2 Modelo de proceso y ventanas

```text
                     ┌─────────────────────── coucou.exe ────────────────────────┐
Claude Code ──stdin──► coucou-hook.exe ══ \\.\pipe\coucou-<SID> ══► pipe.rs (tokio)  │
   ▲                       │ (300 ms para conectar,          │                      │
   └──stdout (allow/deny)──┘  110 s máx. para decidir)       ▼ emit "hook"         │
                     │                                  ┌──────────┐              │
  Win32 GetCursorPos ─► hilo cursor 60 Hz (PollGate) ──►│ WebView2 │ "island"     │
                     │  click-through WS_EX_TRANSPARENT │  island  │ 720×320 px   │
                     │                                  └──────────┘ o 240×6 px   │
  integrations.rs ── 7 pollers HTTP (reqwest) ── emit "integration" ──┘            │
  claude.rs ──────── API de Anthropic (clave en Credential Manager)                │
  tray.rs ────────── icono de bandeja: Open / Settings / Pause / Quit              │
                     │                                  ┌──────────┐              │
                     │   creada oculta al arrancar ───► │ settings │ 560×680      │
                     │                                  └──────────┘              │
                     └────────────────────────────────────────────────────────────┘
```

- **Un solo proceso Rust** con *runtime* tokio (vía `tauri::async_runtime`) y un hilo propio para el cursor. Las WebView2 son procesos aparte gestionados por Edge WebView2.
- **Dos ventanas**: `island` (declarada en `tauri.conf.json`) y `settings` (creada en `setup`, oculta, y solo mostrada/ocultada después). Cerrar Settings la oculta (`prevent_close`).
- **Instancia única** con `tauri-plugin-single-instance`; arranque con Windows con `tauri-plugin-autostart`.

### 2.3 Puntos de entrada

| Entrada | Archivo | Qué hace |
|---|---|---|
| `main()` | `src-tauri/src/main.rs` | `windows_subsystem = "windows"` en release; llama a `coucou_lib::run()`. |
| `run()` | `src-tauri/src/lib.rs` | Carga ajustes, registra plugins, `manage()` del estado, 26 comandos, `setup`: bandeja → ventana settings → estilos de la isla → geometría → hilo de cursor → relé → *pollers*. |
| `main()` del relé | `hook/src/main.rs` | Lee el JSON del hook por stdin, recorta campos grandes, conecta al pipe con presupuesto de tiempo, imprime la decisión. |
| `main()` del front | `src/main.ts` | `Bridge.boot()`, aplica ajustes, se suscribe a `cursor`, `tray`, `screen-changed`, `settings-changed`, `hook`, `integration`, lanza la isla. |
| Settings | `src/settings/main.ts` | Formularios en DOM imperativo (`h()`), sin framework. |

### 2.4 Comunicación

**Comandos (front → Rust)**, todos en `lib.rs`: `boot`, `save_settings`, `set_collapsed`, `set_island_rect`, `focus_window`, `reposition`, `open_url`, `open_in_vscode`, `quit_app`, `hooks_status`, `hooks_preview`, `hooks_apply`, `approval_decision`, `approval_ack`, `approval_decline`, `log_line`, `chat_send`, `chat_reset`, `ingest_file`, `secret_present`, `secret_set`, `secret_clear`, `refresh_integration`, `open_n8n`, `open_settings_window`, `set_paused`.

**Eventos (Rust → front)**, emitidos con `app.emit`/`emit_to`: `cursor` (~60 Hz mientras la isla es visible), `hook` (payload JSON del hook), `integration`, `tray`, `screen-changed`, `settings-changed`.

No hay Event Bus: cada módulo Rust emite directamente a la ventana `island` y la lógica de reacción vive en TypeScript (`island/hooks.ts`, `island/integrations.ts`). **Es la diferencia de fondo con lo que ASTRA necesita.**

**Relé de Claude Code** (lo mejor diseñado del repo):

1. Claude Code ejecuta `coucou-hook.exe <Evento>` en 12 eventos (`SessionStart`, `PreToolUse`, `PermissionRequest`, `Stop`…).
2. El relé conecta a `\\.\pipe\coucou-<SID>` con 300 ms de margen; si no hay servidor, sale con código 0 y stdout vacío → Claude Code sigue como si nada.
3. Antes de enviar nada comprueba con `GetNamedPipeServerProcessId` + token que el servidor del pipe es **el mismo usuario**. El servidor usa `first_pipe_instance(true)` para no servir sobre un pipe ajeno.
4. Solo `PermissionRequest` espera respuesta, en **dos fases**: la isla tiene 800 ms para confirmar (`approval_ack`) que la tarjeta está en pantalla; después, hasta 108 s para la decisión humana. Sin confirmación → silencio → Claude Code pregunta en la terminal.
5. Rust escribe solo `allow`/`deny`; el relé traduce al JSON documentado de Claude Code. El formato de cable vive en un único sitio.

### 2.5 Ventana "island": geometría, click-through y reposo

- La ventana es **fija** (720×320 lógicos) cuando la isla es visible; la isla es un `div` centrado arriba cuyo tamaño anima TypeScript. Cuando está oculta, la ventana se **encoge a una franja de 240×6 px**: el sistema la *hit-testea* y su `mouseenter` despierta la isla. En reposo no hay sondeo de ningún tipo.
- `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`: no roba el foco y no aparece en Alt-Tab. Para escribir en el chat se quita `NOACTIVATE` temporalmente.
- **Click-through**: TypeScript envía el rectángulo de la isla (`set_island_rect`); el hilo de cursor de Rust decide `set_ignore_cursor_events` en el mismo tick de 16 ms en que lee el cursor, con un margen de 14 px. Comentario del autor: un viaje de ida y vuelta por IPC "pierde clics".
- **Arrastrar archivos**: `WS_EX_TRANSPARENT` oculta la ventana a `WindowFromPoint`, así que con el botón izquierdo pulsado toda la ventana acepta el ratón; y como WebView2 registra su propio *drop target* en `Chrome_RenderWidgetHostHWND` y lo rechaza todo, Coucou lo revoca (`RevokeDragDrop`) para que llegue al de wry.
- **Monitores**: cada ~0,5 s (solo mientras el hilo está activo) compara posición/tamaño/escala del monitor objetivo y re-posiciona. Monitor objetivo: principal o el del cursor.
- **Bucle de animación**: `requestAnimationFrame` que **se detiene solo** cuando todo está asentado y la isla está oculta (hubo un bug que lo mantenía vivo; está corregido y documentado).

### 2.6 Persistencia, secretos y logs

| Qué | Dónde | Cómo |
|---|---|---|
| Ajustes | `%APPDATA%\Coucou\settings.json` | Un `struct Settings` plano, `serde`. Sin versión de esquema. `std::fs::write` directo. |
| Relé, buzón, log | `%LOCALAPPDATA%\Coucou\` | `bin\coucou-hook.exe`, `inbox\` (barrido a 7 días), `coucou.log`. |
| Secretos | Windows Credential Manager | Crate `keyring`, servicio `fr.louisraille.coucou`, **lista blanca** de claves. El front solo puede preguntar si una clave existe. |
| Log | `coucou.log` | Texto plano, una línea por evento, se borra al pasar de ~1 MB. Sin niveles ni categorías. |
| `~/.claude/settings.json` | — | Copia fechada, *merge* sin tocar hooks ajenos, diff mostrado, **huella** del contenido revisado, escritura en temporal + `rename`. |

### 2.7 Build, empaquetado y CI

- `npm run tauri dev` / `npm run pack`. El relé se compila antes (`predev`/`prebuild`) y se empaqueta como recurso; al arrancar se copia a `%LOCALAPPDATA%\Coucou\bin`.
- Instaladores **NSIS (por usuario, sin admin) y MSI**. El instalador sin firmar es detectado por Defender como `Trojan:Win32/Wacatac.H!ml` (falso positivo): la publicación está pausada. **Riesgo directo para ASTRA → firma de código** (§7).
- CI `windows.yml` en `windows-latest`: comprueba que la versión coincide en `tauri.conf.json`, `package.json` y `Cargo.toml` (tres fuentes de verdad que se desincronizan).
- CSP estricta (`script-src 'self'`), `withGlobalTauri: false`, *capabilities* mínimas (`core:default`, `autostart:default`): todo lo que toca el sistema pasa por comandos propios.

### 2.8 Licencia y activos — restricción dura

- **Código**: MIT, © 2026 Louis Raillé. Obligación: conservar el aviso de copyright y la licencia en las copias o partes sustanciales.
- **`LICENSE-ASSETS.md`**: el nombre "Coucou", "Mochi", el personaje, el icono, **los sonidos** y las imágenes de `docs/media` y `design/` son de todos los derechos reservados. No se pueden distribuir en una app derivada.
- Consecuencias para ASTRA: **no** copiar `vite.config.ts` tal cual (empaqueta los WAV de macOS), **no** usar `src-tauri/icons`, ni `scripts/gen-icons.mjs` (dibuja a Mochi), ni el `SYSTEM_PROMPT` ("You are Mochi…"), ni `design/prototype`. Los comentarios que citan archivos Swift se reescriben.

### 2.9 Evaluación

**Fortalezas (a conservar como principios):**

- "Nunca bloquear a Claude Code": presupuestos de tiempo explícitos, silencio como respuesta segura.
- Seguridad pensada: SID en el nombre del pipe, verificación del proceso servidor, lista blanca de secretos, ninguna clave cruza al front, sin *shell* al abrir rutas, escritura atómica con huella.
- Rendimiento consciente: reposo sin sondeo, hilo aparcado en `Condvar`, bucle de frames que se apaga.
- Muchos comentarios que explican *por qué* — conocimiento de Windows difícil de redescubrir (WebView2, OLE, GTK).

**Deuda técnica:**

| # | Problema | Impacto en ASTRA |
|---|---|---|
| D1 | Sin Event Bus: Rust emite directo a la ventana; la lógica vive en TS. | Incompatible con "el Core funciona sin UI". Reescribir. |
| D2 | `settings::load()` hace `unwrap_or_default()`: un JSON corrupto o de otra forma **resetea todo en silencio** y el siguiente guardado lo sobrescribe. Sin versión de esquema ni migraciones; escritura no atómica. | Pérdida de datos. Reescribir con esquema versionado. |
| D3 | `panic = "abort"` en el perfil release compartido + 26 `lock().unwrap()`. Un pánico en cualquier servicio mata el proceso. | Incompatible con aislamiento de errores. `abort` solo para el relé. |
| D4 | `island.ts` (898 líneas) mezcla geometría, entrada, render de Mochi, coreografía, DOM. | No reutilizable. Reescribir en módulos. |
| D5 | Textos en inglés incrustados en Rust y TS (bandeja, errores, Settings). | Sin i18n. Reescribir. |
| D6 | Log sin niveles, categorías ni redacción; algunos `eprintln!` se pierden (no hay consola). | Reemplazar por `tracing`. |
| D7 | Detección de cambios de monitor por sondeo. | Pasar a `WM_DISPLAYCHANGE`/`WM_DPICHANGED`. |
| D8 | Dos versiones del crate `windows` (0.61 y 0.62). | Alinear con la de Tauri: menos tiempo de compilación y binario. |
| D9 | Integraciones (Stripe, Vercel…) dentro del binario. | En ASTRA serían plugins, no Core. |
| D10 | Ventana de Settings creada al arrancar "porque si no sale en blanco". La causa documentada por Tauri es otra (ver R4). | Crear ventanas desde comandos `async`/otro hilo, bajo demanda. |
| D11 | Pocos tests en Rust (15) y ninguno en TS. | Base de tests desde el día 1. |

---

## 3. Decisión estratégica: repositorio nuevo + portado selectivo

| Opción | Pros | Contras |
|---|---|---|
| A. *Fork* de Coucou y transformarlo | Arranca compilando. | Histórico y `identifier` ajenos, activos con licencia restrictiva entrelazados (sonidos en build), más de la mitad del código a borrar, el monolito de UI a desmontar igualmente, riesgo de que ASTRA "herede" la forma de Coucou. |
| **B. Repo nuevo, portar módulos concretos** ✅ | Arquitectura propia desde el primer commit, sin activos ajenos, cada módulo portado se revisa y se adapta. | Hay que re-ensamblar el arranque de Tauri (poco código). |
| C. Repo nuevo sin mirar Coucou | Máxima libertad. | Tirar conocimiento caro (WebView2, pipe, click-through). |

**Recomendación: B.** Cada archivo portado lleva una cabecera `Portions adapted from Coucou (https://github.com/Louis-CFM/coucou), Copyright (c) 2026 Louis Raillé, MIT License` y el texto MIT completo se incluye en `THIRD_PARTY_NOTICES.md`, que también se muestra en *Settings → Acerca de*.

---

## 4. Inventario: reutilizar, modificar, eliminar, reescribir

| Pieza de Coucou | Decisión | Destino en ASTRA / motivo |
|---|---|---|
| `hook/` (relé) | **Reutilizar** casi íntegro | `crates/astra-hook`. Renombrar pipe a `\\.\pipe\astra-<SID>`, mensajes y JSON de denegación. Mantener `panic=abort`, presupuestos y verificación de usuario. |
| `pipe.rs` | **Reutilizar + modificar** | `services/agents/claude_code/relay.rs`. Publicar en el Event Bus (`ai.agent.*`) en lugar de emitir a una ventana. Añadir **DACL explícita** (solo usuario actual) al crear el pipe. Quitar rama Linux. |
| `hooks.rs` (instalar en `settings.json`) | **Reutilizar** | `services/agents/claude_code/install.rs`. El patrón (copia, merge, diff, huella, temporal+rename) se generaliza a `storage::atomic_write`. |
| `secrets.rs` | **Modificar** | `core/secrets`. Servicio `app.astra.desktop` (provisional), lista blanca ampliable por proveedores IA/plugins, + DPAPI para blobs > 2.560 bytes (límite de `CredWrite`). |
| `platform/windows.rs` | **Reutilizar por partes** | `platform/win32/window.rs`: `make_non_activating`, `set_activating`, `cursor_physical`, `left_button_down`, `unblock_webview_drops`, `find_on_path`, `no_console`, `current_user_sid`. |
| `island.rs` | **Modificar** | Ideas a conservar: `PollGate` (hilo aparcado), decisión de click-through en Rust con rectángulo enviado por el front, conversión lógica↔física por monitor. Se convierte en `surfaces/` + `platform/input`. Tamaños y "monitor del cursor" desaparecen. |
| `tray.rs` | **Modificar** | Menú localizado; acciones como comandos del Core. |
| `log.rs` | **Reescribir** | `tracing` + `tracing-appender` con rotación, categorías, redacción de secretos, *ring buffer* para Developer Mode. |
| `settings.rs` | **Reescribir** | `core/config`: esquema versionado por dominio, migraciones, validación, escritura atómica, *last-known-good*. |
| `claude.rs` | **Reescribir** sobre lo existente | `services/ai/providers/claude.rs` detrás del trait `AiProvider`. Se aprovecha la construcción de bloques (PDF/imagen/texto). Sin *prompt* de Mochi; streaming; cancelación. |
| `files.rs` | **Posponer** | Patrón de buzón útil para File Actions (fase posterior). |
| `integrations.rs` | **Eliminar** del Core | Posibles plugins en la fase 11. |
| `lib.rs` | **Reescribir** | Arranque por fases del Core (§5.3). Conservar el aprendizaje de `BROWSER_ARGS` idénticos en todas las WebView2. |
| `core/anim.ts` (`Spring`, `Tracked`, `cubicBezier`) | **Reutilizar como semilla** | `ui/motion`: muelle con subpasos a 240 Hz parametrizado por *response/damping*; ampliar a 2D, transferencia de velocidad, tokens. |
| `island/fsm.ts` | **Patrón** | Máquina de estados pura y testeable → `PresenceMachine` del Bubble (estados distintos). |
| `core/bridge.ts` | **Patrón** | *Wrapper* tipado que no hace nada fuera de Tauri (permite iterar el aspecto con `npm run dev`). Tipos generados desde Rust. |
| `island/island.ts`, `views/*`, `style.css` | **Eliminar** | Monolito específico de Coucou. |
| `mochi/*`, `upload/*`, `core/sound.ts`, sonidos, iconos, `gen-icons.mjs` | **Eliminar** | Identidad de Coucou, licencia restrictiva. |
| `settings/*` | **Eliminar** | ASTRA Settings es una app completa nueva. |
| `platform/linux.rs`, `hook/src/unix.rs`, `tauri.linux.conf.json` | **Eliminar** | Windows primero (spec §101). Se conserva la frontera `platform::` por higiene, no para multiplataforma. |
| `NotchBuddy/`, `docs/`, `design/`, `scripts/`, `tests/` | **Eliminar** | macOS/iOS y web de Coucou. |
| `.github/workflows/windows.yml` | **Modificar** | CI de ASTRA en `windows-latest`; versión en un único sitio. |
| `tauri.conf.json` (CSP, NSIS por usuario, MSI) | **Modificar** | Nuevo `identifier`, ventanas, CSP equivalente. |

---
## 5. Arquitectura propuesta para ASTRA

### 5.1 Principios convertidos en reglas de arquitectura

| Principio | Regla técnica que lo hace cumplir |
|---|---|
| *Mismo cerebro, distinto cuerpo* | Los cuerpos (Bubble, Notch…) **solo** reciben *Actividades* del Presenter y **solo** emiten *Intenciones* (`media.toggle`, `activity.dismiss`). Nunca llaman a un servicio ni escuchan eventos crudos. |
| El Core funciona sin UI | El Core arranca, corre y se apaga sin ninguna WebView. Cerrar o perder una ventana es un evento más (`ui.surface.lost`). |
| No mostrar información: hacer que aparezca | Ningún evento llega a la pantalla sin pasar por las reglas del Presenter (prioridad, relevancia, contexto). |
| Predictibilidad | Toda Actividad lleva un `reason` legible ("Spotify empezó a reproducir"); toda acción de IA, automatización o plugin queda en un registro de auditoría. |
| Seguridad por defecto | Todo lo que toca el sistema pasa por el `PermissionBroker`. Los secretos nunca cruzan al front. |
| Rendimiento | En reposo: ningún hilo despierta más de lo imprescindible, ningún `requestAnimationFrame` vivo, sondeos solo con un consumidor visible. |
| Prioridades (§123) | Seguridad > estabilidad > rendimiento > UX > arquitectura > visual > features — se usa para resolver conflictos en las ADR. |

### 5.2 Modelo de procesos

```text
astra.exe  (un único proceso de Core, instancia única)
├── Core Rust (tokio)            ciclo de vida, bus, config, permisos, servicios, presenter
├── Hilo "platform pump"         ventana Win32 oculta: mensajes del sistema → eventos
├── Hilo "input"                 proximidad del cursor / click-through (patrón PollGate)
├── WebView2 "surface"           el cuerpo activo (Bubble o Notch)        ← proceso renderer aparte
└── WebView2 "settings"          ASTRA Settings, creada bajo demanda      ← proceso renderer aparte

astra-hook.exe                    relé de Claude Code (proceso efímero, lo lanza Claude Code)
astra-plugin-host.exe (fase 11)   ejecución aislada de plugins
```

- Un fallo del renderer de una WebView no tumba el Core; el Core recrea la superficie. **[verificar]** qué expone `wry 0.57` del evento `ProcessFailed` de WebView2; si no lo expone, *watchdog* por latido desde el front.
- Perfil release del Core con `panic = "unwind"`: cada servicio corre bajo un supervisor que convierte un pánico en `service.failed` y reinicia con *backoff*. El relé mantiene `panic = "abort"` (arranque rápido, nada que proteger).
- `parking_lot::Mutex` (sin envenenamiento) en lugar de `std::sync::Mutex` + `unwrap()`.

### 5.3 Capas

```text
┌───────────────────────────────── UI (TypeScript) ─────────────────────────────────┐
│  Bodies: Bubble · Notch · (Sidebar…)     Settings app      Shared: components,     │
│  render + motion + interacción           (ventana propia)   tokens, motion, i18n   │
└──────────▲ Actividades / Estado visual ──────────────────────│ Intenciones ─────────┘
           │                     IPC Tauri (comandos + eventos, tipos generados)
┌──────────┴──────────────────────── ASTRA CORE (Rust) ──────────────▼───────────────┐
│ DisplayModeManager ── Surfaces (ventanas, geometría, monitor, click-through)        │
│        ▲                                                                            │
│ Presenter (contexto · prioridad · relevancia · arbitraje) ◄── StateStore            │
│        ▲                                                       ▲                    │
│ ═══════════════════════════ EVENT BUS ═════════════════════════╪══════════════════  │
│        ▲            ▲              ▲              ▲             │                   │
│   Services     Automation     AI + Tools    Plugin host    Config · Permissions ·   │
│ (media, clip,  (WHEN/IF/THEN)  (providers)   (fase 11)      Secrets · Storage ·     │
│  system…)                                                   Logging · Lifecycle     │
│        ▲                                                                            │
│ PLATFORM (Win32/WinRT): ventanas, monitores, DPI, entrada, energía, sesión,         │
│           portapapeles, audio, medios, procesos, hardware                           │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

### 5.4 ASTRA Core

#### 5.4.1 Ciclo de vida

```text
Booting ─► Ready ─► (Suspending ⇄ Resuming) ─► ShuttingDown
```

Arranque por fases, cada una con su presupuesto de tiempo y registrada en el log:

1. Rutas + logging (lo primero, para poder registrar lo demás).
2. Instancia única (si ya existe: reenviar argumentos — p. ej. `--settings` — y salir).
3. Config: cargar → migrar → validar (§5.4.3).
4. Event Bus + StateStore.
5. Secrets, PermissionBroker.
6. Platform pump (mensajes del sistema).
7. Servicios **habilitados** (los demás no arrancan).
8. Presenter + DisplayModeManager → superficie del modo activo.
9. Bandeja.

Suspensión de Windows (`PBT_APMSUSPEND`): servicios en pausa, sondeos parados, estado persistido. Reanudación (`PBT_APMRESUMEAUTOMATIC`) y desbloqueo de sesión (`WTS_SESSION_UNLOCK`): revalidar monitores y reanudar. Salir de ASTRA solo desde la bandeja, el Command Palette o Settings → "Salir de ASTRA".

#### 5.4.2 Event Bus

Dos primitivas distintas, porque son problemas distintos:

| Tipo | Ejemplos | Implementación |
|---|---|---|
| **Eventos** (algo ocurrió) | `media.started`, `download.completed`, `battery.low`, `automation.failed` | `tokio::sync::broadcast` acotado. Un suscriptor lento recibe `Lagged(n)` → se registra, nunca bloquea al emisor. |
| **Estado** (cómo están las cosas ahora) | volumen, batería, "qué suena", monitor activo | `StateStore` con `tokio::sync::watch` por clave: el consumidor ve el último valor, sin inundación. `volume.changed` a 60 Hz no cuesta nada. |

Sobre de evento (tipado en Rust, exportado a TS):

```rust
pub struct Event {
    pub id: EventId,          // ULID: ordenable, único
    pub ts: Timestamp,
    pub topic: Topic,         // "media.changed" — catálogo cerrado + "plugin.<id>.*"
    pub source: Source,       // Core | Service(id) | Plugin(id) | Ui(surface) | Automation(id) | Ai
    pub payload: Payload,     // enum tipado por topic; serde + ts-rs
    pub correlation: Option<EventId>, // cadena causal: automatización → acción → resultado
}
```

- **Catálogo de topics** en un crate (`astra-events`) con un tipo por payload: el Event Inspector, el SDK y las automatizaciones comparten esquema. Versionado del payload por topic.
- Suscripción por prefijo (`media.*`). Los plugins se suscriben a través de un `PermissionedBus` (requiere `events.read` y alcance de topics).
- El bus **no** se reenvía a la UI. La UI recibe Actividades. Developer Mode recibe un muestreo del bus a través de un *ring buffer* (p. ej. últimos 2.000 eventos) bajo demanda.
- Sin persistencia por defecto (el historial que importa — notificaciones, automatizaciones, auditoría — lo guarda su servicio en SQLite).

#### 5.4.3 Configuración y almacenamiento

**Ubicación**: `%LOCALAPPDATA%\ASTRA\` obtenida con `SHGetKnownFolderPath(FOLDERID_LocalAppData)`. Se descarta `%APPDATA%` (Roaming) a propósito: en equipos de dominio con perfiles móviles se sincroniza, y la spec exige *sin sincronización automática*. Si en el futuro se empaqueta como MSIX, Windows redirige esa ruta al contenedor del paquete **[verificar]** — la capa `storage::paths` lo aísla.

```text
%LOCALAPPDATA%\ASTRA\
├── config\      general.json, appearance.json, motion.json, … (uno por dominio, con schemaVersion)
├── state\       surface.json (posición del Bubble, monitor), ui.json — escrituras con debounce
├── data\        astra.db (SQLite, WAL): clipboard, historial de notificaciones, auditoría, ejecuciones
├── cache\       carátulas, iconos de apps — borrable sin pérdida
├── logs\        astra.log rotado por tamaño/días
├── backups\     *.astra-backup locales
├── plugins\     plugins instalados (fase 11)
├── themes\      temas de usuario
├── locales\     traducciones de usuario/override (las de serie van en el binario)
└── secrets\     blobs DPAPI > 2.560 bytes (las claves normales van al Credential Manager)
```

**Reglas:**

- Cada archivo de config: `{ "schemaVersion": N, ... }`. Migraciones encadenadas `vN → vN+1`, puras y con tests de *fixtures* (§10).
- **Escritura atómica**: temporal en la misma carpeta + `ReplaceFileW`/`MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`. Se guarda `*.json.bak` como *last-known-good*.
- **Lectura que falla** (JSON inválido, campo desconocido de una versión futura): el archivo se renombra a `*.corrupt-<fecha>`, se carga el `.bak` o los valores por defecto, se registra y se avisa al usuario. **Nunca** se sobrescribe en silencio (corrige D2).
- Estado volátil (posición del Bubble) con *debounce* (~500 ms tras el último cambio) y volcado síncrono en apagado: sin escrituras constantes.
- SQLite con `rusqlite` (bundled) y migraciones versionadas (`rusqlite_migration` u otra equivalente, decidir en fase 1).

#### 5.4.4 Permisos

```text
Principal  × Capability                    × Grant
core         system.read / system.write       deny | ask | allow_once | allow_always
ui:<surf>    filesystem.read{scope}            + confirmación obligatoria para acciones
plugin:<id>  filesystem.write{scope}             marcadas como destructivas
ai           process.read / process.write
automation   network{hosts} · clipboard.* · media · ai · settings · events.read/write
```

- `PermissionBroker::check(principal, capability, action) -> Decision`. `ask` produce una petición de consentimiento que el Presenter muestra (Notch/Bubble para lo rápido, Settings para lo complejo).
- Cada herramienta/acción declara su **nivel de riesgo**: `read`, `write`, `destructive`. `destructive` **siempre** requiere confirmación con vista previa ("Se borrarán 12 archivos: …"), aunque exista un permiso persistente (spec §91–92).
- Registro de auditoría en SQLite: quién, qué, cuándo, con qué permiso, resultado.

#### 5.4.5 Logging

`tracing` con categorías como *targets* (`core`, `ui`, `windows`, `plugin`, `ai`, `automation`, `media`, `notification`, `clipboard`, `security`, `backup`), niveles, archivo rotado (`tracing-appender`) y una capa de **redacción** (claves, tokens, rutas de `secrets\`). El front escribe en el mismo log vía un comando. Developer Mode lee un *ring buffer* en memoria.

#### 5.4.6 Secretos

Portado de `secrets.rs`: lista blanca, el front solo puede preguntar *si existe* una clave. Credential Manager para claves (≤ 2.560 bytes por credencial — `CRED_MAX_CREDENTIAL_BLOB_SIZE`), DPAPI (`CryptProtectData`, ámbito usuario) para blobs mayores. **Limitación honesta**: ambos protegen frente a otros usuarios y frente a copiar el disco, **no** frente a un programa malicioso que ya corre con tu usuario. Se dirá así en *Privacidad*.

### 5.5 Servicios

```rust
#[async_trait]
pub trait Service: Send + Sync {
    fn id(&self) -> ServiceId;
    fn required_capabilities(&self) -> &[Capability];
    async fn start(&self, ctx: ServiceCtx) -> Result<()>;   // ctx: bus, state, config, cadence
    async fn stop(&self) -> Result<()>;
}
```

- **Supervisor**: cada servicio en su tarea; pánico o error → `service.failed`, reintento con *backoff* exponencial, estado `degraded` tras N fallos (visible en Developer Mode). Nunca tumba el Core.
- **Cadencia**: los servicios con sondeo (sistema) reciben un `Cadence` del Presenter: `Idle` (baja o ninguna), `Visible` (panel abierto), `Gaming` (mínima). Preferencia absoluta por APIs con eventos frente a sondeo (§6).
- Arranque perezoso: un servicio deshabilitado en Settings no se instancia.

### 5.6 Del evento a la pantalla: Presenter

```text
Evento ─► Reglas de relevancia ─► Actividad ─► Arbitraje ─► DisplayModeManager ─► Cuerpo
          (¿merece aparecer?)                 (¿cuál manda?)
```

```rust
pub struct Activity {
    pub id: ActivityId,
    pub kind: ActivityKind,        // Media | Agent | Download | Device | Notification | System | Consent | Plugin
    pub priority: Priority,        // Silent | Low | Normal | High | Critical
    pub content: ActivityContent,  // tipado por kind (título, artista, progreso, acciones…)
    pub actions: Vec<ActionRef>,   // intenciones permitidas desde el cuerpo
    pub lifetime: Lifetime,        // Ttl(dur) | WhileTrue(StateKey) | UntilDismissed
    pub reason: LocalizedText,     // por qué está en pantalla (predictibilidad)
    pub source: Source,
}
```

- **Relevancia**: reglas declarativas y testeables (no aprendizaje automático): prioridad por fuente, preferencias del usuario, horas de silencio, pantalla completa, Gaming Mode, aplicación en primer plano.
- **Arbitraje**: una Actividad principal + indicadores secundarios. `Critical` desplaza; `High` puede abrir; `Normal` se encola o se muestra compacta; `Low` solo indicador; `Silent` solo historial.
- El **nivel de expansión** (0–3, spec §27) lo decide el cuerpo según interacción; el Presenter solo sugiere (`level_hint`). *Expand only as much as necessary*: el contenido declara su tamaño intrínseco; el cuerpo crece hasta ahí.

### 5.7 DisplayModeManager y superficies

- Posee: modo activo (`Bubble | Notch | …`), monitor seleccionado, la ventana `surface`, la geometría y el click-through.
- **Una sola ventana `surface`** aloja el cuerpo activo; cambiar de modo = animar salida → reconfigurar ventana → montar el otro cuerpo (import diferido). Se evita crear y destruir WebView2 en caliente.
- Las ventanas se crean desde comandos `async` / hilos separados: la documentación de Tauri advierte que `WebviewWindowBuilder` **se bloquea en Windows** si se usa en un comando síncrono o en un *event handler* (explica el D10 de Coucou).
- Todas las WebView2 comparten exactamente los mismos `additionalBrowserArgs` (aprendizaje de Coucou: un entorno WebView2 por app).
- **Identidad estable de monitor**: los nombres `\\.\DISPLAYn` cambian entre arranques. Se guarda el `monitorDevicePath` de `QueryDisplayConfig`/`DisplayConfigGetDeviceInfo` + tamaño/posición como pistas; si el monitor ya no existe, *fallback* al principal y la posición se proyecta proporcionalmente dentro del área de trabajo.

**Notch**: ventana anclada arriba-centro del monitor elegido, con el tamaño de la envolvente del nivel actual y click-through fuera de la forma (patrón probado de Coucou). Idle = una pequeña forma visible, no clicable salvo en su zona con margen.

**Bubble**: ventana del tamaño del cuerpo + margen (sombra/overshoot). Cómo se mueve durante el arrastre y cómo se detecta la proximidad en reposo **no se puede decidir sobre el papel** → Spikes S1 y S2 (§10.1).

### 5.8 Sistema de UI

**Stack**: TypeScript estricto + Vite + **SolidJS** (decidido, §12 D-1). Motivos: reactividad de grano fino sin DOM virtual (actualizaciones baratas a 60 fps), runtime pequeño, JSX tipado. Settings —16 categorías, búsqueda, formularios— necesita componentes; los cuerpos necesitan render barato. El motor de motion es independiente del framework.

**Design tokens** — una única fuente (`packages/tokens/tokens.json`) genera: variables CSS, constantes TS y constantes Rust (los muelles que mueven ventanas viven en Rust y deben sentirse igual que los de la UI). Temas (Dark, Light, Custom) = conjuntos de valores sobre los mismos tokens.

**Motion** — evolución de `anim.ts` de Coucou:

- Muelle semi-implícito con subpasos a 240 Hz (estable aunque se pierda un frame), parametrizado por `response`/`damping`; versión 2D; **transferencia de velocidad** (soltar tras arrastrar continúa con la velocidad real del gesto).
- Tokens con nombre: `spring.snappy`, `spring.gentle`, `spring.morph`, `spring.snap`; *overshoot* acotado (refinado, no juguetón).
- Un único *scheduler* de frames por ventana que **se apaga** cuando todo está asentado.
- Morphing por interpolación de anchura/altura/radio/material, nunca *fade-out + fade-in* de dos paneles.
- *Reduced motion*: respeta `prefers-reduced-motion` (WebView2 sigue el ajuste "Efectos de animación" de Windows) además del preset de ASTRA; los muelles pasan a críticamente amortiguados y cortos, sin overshoot ni inercia.

**Material** — ver limitación L-Blur (§6): el material por defecto será un "vidrio sólido" (tinte casi opaco, luz interior, sombra) que no depende de desenfocar el escritorio. Mica/Acrylic real solo si el Spike S3 demuestra que es viable sin coste en arrastre.

**i18n** — claves (`settings.general.title`) con mensajes ICU (plurales, género) en `locales/<bcp47>.json`, compartidas por Rust (bandeja, diálogos nativos) y TS. Cadena de *fallback* `es-MX → es → en-US`. Idioma = `auto | <etiqueta>`; `auto` usa `GetUserPreferredUILanguages` (idioma de la interfaz de Windows, no el formato regional). Selección manual gana siempre (spec §49). Cambio en caliente: evento `locale.changed` → todas las superficies recargan mensajes.

### 5.9 Contrato IPC

- Tipos generados desde Rust (`ts-rs`, o `tauri-specta` si su versión estable encaja — decidir en fase 1). Nada de tipos escritos a mano por duplicado.
- Comandos por espacio de nombres (`surface.*`, `settings.*`, `media.*`, `intent.*`), validados en Rust.
- **Permisos por ventana**: la superficie no puede invocar comandos de Settings (escritura de config, secretos). Tauri 2 permite definir permisos para comandos propios de la app por ventana **[verificar mecanismo exacto en Tauri 2.12]**.
- Se conservan: CSP estricta, `withGlobalTauri: false`, sin contenido remoto en las WebView, texto de notificaciones/plugins insertado siempre como texto, nunca HTML.

### 5.10 ASTRA Settings

Ventana independiente (`settings`), creada bajo demanda, cerrarla la destruye o la oculta según memoria medida (decidir en fase 4). Sidebar + búsqueda + 16 categorías de la spec. Las *previews* (Appearance, Motion) montan **el mismo cuerpo real** en modo demostración con Actividades simuladas — no animaciones de prueba aparte (spec §112).

### 5.11 IA

```rust
#[async_trait]
pub trait AiProvider: Send + Sync {
    fn id(&self) -> ProviderId;                         // claude, openai, gemini, ollama, custom
    async fn models(&self) -> Result<Vec<ModelInfo>>;
    async fn stream(&self, req: AiRequest) -> Result<BoxStream<'static, AiDelta>>;
    fn capabilities(&self) -> ProviderCaps;            // tools, visión, documentos
}
```

- **Tool Registry**: cada herramienta declara esquema JSON, capacidad requerida y riesgo. Flujo: la IA propone → `PermissionBroker` → confirmación si `write`/`destructive` → ejecución → resultado + auditoría.
- **Consentimiento de contexto** (spec §115): política por proveedor y tipo de contexto (`ask | always | never`); antes de enviar se muestra *qué, por qué y a quién*. Las instrucciones contenidas en el contexto (texto copiado, archivos) **nunca** autorizan herramientas por sí solas (defensa frente a *prompt injection*).
- **Agentes externos** (Claude Code vía hooks) son un servicio distinto de los proveedores de API: el relé de Coucou se integra aquí y produce Actividades `Agent`.

### 5.12 Plugins (diseño diferido a la fase 11, restricciones desde ya)

- Manifest según spec §42; permisos según §43.
- **Nunca** se ejecuta código de plugin dentro de las WebView de ASTRA (tendría acceso al IPC). Candidato principal: componentes **WebAssembly** (wasmtime) en `astra-plugin-host.exe`, con *imports* mapeados a capacidades; un plugin colgado o que falla no afecta al Core.
- UI de plugins **declarativa** (descriptores renderizados con componentes de ASTRA) → coherencia visual garantizada.
- Lo que el Core debe dejar preparado ahora: `Source::Plugin`, topics `plugin.<id>.*`, el `PermissionedBus` y el `PermissionBroker` con principales genéricos.

### 5.13 Modelo de amenazas (resumen)

| Amenaza | Defensa |
|---|---|
| Otro usuario local habla con el pipe | SID en el nombre + `first_pipe_instance` + **DACL explícita** (nuevo) + verificación del servidor en el relé. |
| Plugin malicioso | Proceso aislado, capacidades explícitas, sin acceso a secretos ni a la WebView. |
| *Prompt injection* vía portapapeles/archivos | Herramientas con riesgo, confirmación obligatoria, el contexto no concede permisos. |
| XSS en una WebView | CSP estricta, sin contenido remoto, texto nunca interpretado como HTML. |
| Secretos en logs/backups | Redacción en `tracing`; backups excluyen secretos salvo cifrado con contraseña explícito. |
| Automatización que ejecuta comandos | Solo acciones creadas por el usuario; la IA puede *proponer*, no crear-y-ejecutar en silencio; PowerShell/comandos con confirmación la primera vez y auditoría siempre. |
| Actualización manipulada | `tauri-plugin-updater` con firma (minisign) + instalador firmado con certificado de código. |

---
## 6. Limitaciones de Windows y APIs reales

Leyenda: ✅ verificado (documentación oficial o código de Coucou en producción) · 🔎 **[verificar]** antes de comprometerse · ⛔ no posible en general.

| Área | API / mecanismo | Versión mínima | Limitación relevante | Estado |
|---|---|---|---|---|
| Ventana flotante | Tauri `transparent` + `always_on_top` + `WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW` | Win10 | No puede quedar por encima de los elementos del *shell* (menú Inicio, centro de notificaciones) ni de un juego en pantalla completa exclusiva. | ✅ (Coucou) / 🔎 detalle de bandas del *shell* |
| Click-through selectivo | `WS_EX_TRANSPARENT` conmutado desde Rust con el rectángulo de la forma | Win10 | Una ventana `TRANSPARENT` no es *drop target* para OLE (Coucou lo resuelve). | ✅ (Coucou) |
| DPI | Per-Monitor v2 (declarado por Tauri/tao), `WM_DPICHANGED` | Win10 1703 | Monitores con escalas distintas: re-aplicar tamaño físico al cambiar de monitor. | ✅ patrón Coucou · 🔎 manifiesto exacto de tao |
| Cambios de pantallas | `WM_DISPLAYCHANGE` | — | Es un mensaje de difusión: **no llega a ventanas *message-only*** (`HWND_MESSAGE`); el *platform pump* usa una ventana oculta de nivel superior. | ✅ |
| Identidad de monitor | `QueryDisplayConfig` + `DisplayConfigGetDeviceInfo` (`monitorDevicePath`) | Win7 | `\\.\DISPLAYn` no es estable entre arranques. | ✅ API · 🔎 estabilidad con docks/KVM |
| Pantalla completa / juego | `SHQueryUserNotificationState` (`QUNS_BUSY`, `QUNS_RUNNING_D3D_FULL_SCREEN`, `QUNS_PRESENTATION_MODE`) + `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT)` + rect. de la ventana en primer plano vs monitor | Vista+ | No hay API oficial de "esto es un juego": heurística + lista del usuario. ⛔ dibujar encima de pantalla completa **exclusiva**. | ✅ API · heurística por diseñar |
| Medios | `Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager` (SMTC) | Win10 1809 | Solo apps que publican en SMTC (Spotify, navegadores, la mayoría de reproductores). La posición/progreso es irregular según la app. Funciona en apps de escritorio sin empaquetar. | ✅ |
| Notificaciones **de otras apps** | `UserNotificationListener` | Win10 | Requiere **identidad de paquete** + capacidad `userNotificationListener` + consentimiento (`RequestAccessAsync`). Solo notificaciones *toast*. Una app Tauri sin empaquetar **no** puede usarla. | ✅ requisito · 🔎 viabilidad con paquete *sparse* |
| Notificaciones **propias** | Internas (Presenter) + *toast* de Windows opcional | Win10 | Toasts sin empaquetar requieren AUMID registrado. | 🔎 |
| Volumen / dispositivo de audio | Core Audio: `IAudioEndpointVolume` + callback, `IMMNotificationClient` | Vista+ | Basado en eventos, sin sondeo. | ✅ API conocida |
| Brillo | WMI `WmiMonitorBrightness*` (paneles internos); DDC/CI `dxva2` (externos) | — | Monitores externos: soporte DDC/CI irregular. | 🔎 |
| Batería / energía | `GetSystemPowerStatus` + `RegisterPowerSettingNotification` (`GUID_BATTERY_PERCENTAGE_REMAINING`, `GUID_ACDC_POWER_SOURCE`) | Vista+ | — | ✅ API conocida |
| Suspensión / bloqueo | `WM_POWERBROADCAST`, `WTSRegisterSessionNotification` | — | — | ✅ |
| Red | `INetworkListManager` + eventos / `NetworkInformation.NetworkStatusChanged` | Win8+ | — | 🔎 elegir una |
| Bluetooth | `Windows.Devices.Enumeration.DeviceWatcher` + `BluetoothDevice.ConnectionStatusChanged` | Win10 | Nivel de batería de auriculares: sin API pública estable conocida. | 🔎 |
| Portapapeles | `AddClipboardFormatListener` → `WM_CLIPBOARDUPDATE` | Vista+ | **Obligatorio respetar** `ExcludeClipboardContentFromMonitorProcessing` y `CanIncludeInClipboardHistory = 0` (gestores de contraseñas). | ✅ |
| Descargas | — | — | ⛔ No hay API del sistema. Opciones: vigilar la carpeta Descargas (`ReadDirectoryChangesW`, archivos `.crdownload`/`.part`) → progreso **indeterminado**; progreso exacto solo con extensión de navegador + *native messaging* (plugin futuro). | ✅ conclusión |
| Atajos globales | `RegisterHotKey` (`tauri-plugin-global-shortcut`) | — | Falla si otra app ya tiene la combinación → informar y proponer otra. `Ctrl+Alt+Space` puede chocar con IMEs/otras apps. | ✅ |
| Idioma | `GetUserPreferredUILanguages` | Vista+ | Distinguir idioma de interfaz y formato regional. | ✅ API · 🔎 notificación de cambio |
| Movimiento reducido | `SPI_GETCLIENTAREAANIMATION`; `prefers-reduced-motion` en WebView2 | — | — | ✅ (MDN documenta el ajuste de Windows 11) |
| Tema / contraste | `prefers-color-scheme`, `forced-colors`; `WM_SETTINGCHANGE` `ImmersiveColorSet` | Win10 | — | ✅ |
| CPU / RAM / disco / red | `GetSystemTimes`, `GlobalMemoryStatusEx`, PDH (crate `sysinfo`) | — | — | ✅ |
| GPU % / VRAM | PDH `GPU Engine` / `GPU Adapter Memory`; DXGI `QueryVideoMemoryInfo` | Win10 1709 | — | 🔎 |
| Temperaturas | WMI `MSAcpi_ThermalZoneTemperature`; SDK de fabricante (NVAPI/ADLX) | — | ⛔ en general: WMI suele requerir admin o no existir. Se mostrará "no disponible". | ✅ conclusión |
| FPS | ETW de *present* (PresentMon) | Win10 | Requiere pertenecer al grupo **Performance Log Users** o admin. No por defecto. | ✅ |
| Blur / material (**L-Blur**) | DWM `DWMWA_SYSTEMBACKDROP_TYPE` (Mica/Acrylic), `window-vibrancy` | Win11 22H2 (build 22621) | Se aplica a **toda la ventana rectangular**, no a una forma que se deforma. `window-vibrancy` avisa: *acrylic* tiene "bad performance when resizing/dragging" en Win10 1903+ y Win11 22000. **`backdrop-filter` en una WebView transparente solo desenfoca el contenido de la propia página, no el escritorio.** | ✅ (doc. crate) · 🔎 S3 |
| Esquinas redondeadas nativas | `DWMWA_WINDOW_CORNER_PREFERENCE` | Win11 | Radios fijos del sistema; no sirve para morphing. | ✅ |
| Secretos | Credential Manager (`CredWrite`, blob ≤ 2.560 bytes), DPAPI | — | No protege frente a malware con tu mismo usuario. | ✅ |
| Arranque con Windows | `HKCU\...\Run` (`tauri-plugin-autostart`); `StartupTask` si MSIX | — | — | ✅ |

**Versión mínima (decidida, §12 D-4)**: **solo Windows 11**. Mica/Acrylic de sistema requieren 22H2 (build 22621); en 21H2 el material cae al "vidrio sólido". Windows 10 queda fuera (sin soporte general desde octubre de 2025).

---

## 7. Riesgos técnicos

| ID | Riesgo | Prob. | Impacto | Mitigación |
|---|---|---|---|---|
| R1 | **Arrastre del Bubble** a 60 fps moviendo una ventana del SO: *jitter* por IPC o por `SetWindowPos` fuera de vsync. | Alta | Alto (es la sensación central) | Spike S1: comparar (a) muelle de posición en Rust sincronizado con `DwmFlush` y (b) "escenario" transparente temporal del tamaño del monitor solo durante el arrastre. Medir frames perdidos a 100/150/200 %. |
| R2 | Detección de proximidad en reposo cuesta CPU o roba clics en el borde. | Media | Alto | Spike S2: (a) franja de activación de Coucou (0 % CPU, pero intercepta clics en el borde: pestañas del navegador maximizado), (b) sondeo adaptativo de `GetCursorPos` (10–15 Hz lejos, 60 Hz cerca), (c) **Raw Input** con `RIDEV_INPUTSINK` (solo hay trabajo cuando el ratón se mueve). Sin *low-level hooks* por defecto. |
| R3 | El blur/material "premium" no es posible tal como se imagina (L-Blur). | Alta | Medio | Material por defecto que no depende del blur; S3 decide si Mica/Acrylic aporta sin coste. |
| R4 | WebView2 y creación de ventanas: *deadlock* en comandos síncronos; ventanas en blanco con argumentos distintos. | Media | Medio | Crear solo desde `async`/otro hilo; argumentos idénticos; una superficie compartida por cuerpos. |
| R5 | Memoria: cada WebView2 añade procesos renderer. | Alta | Medio | Medir línea base en M1; Settings bajo demanda; un solo renderer para los cuerpos. |
| R6 | Notificaciones de terceros imposibles sin empaquetado. | Cierta | Alto para la fase 5 | Decidir pronto entre MSIX, paquete *sparse* o renunciar a leer notificaciones ajenas (§12). |
| R7 | Defender/SmartScreen marcan el instalador sin firmar (le ocurrió a Coucou). | Alta | Alto en distribución | Firma de código (certificado OV/EV o Azure Trusted Signing) antes de cualquier distribución pública. |
| R8 | Juegos y anti-cheat: ventanas *topmost*, *hooks* o inyección pueden molestar. | Media | Alto | Sin DLL injection, sin *hooks* de bajo nivel por defecto, `WINEVENT_OUTOFCONTEXT`, ocultarse en pantalla completa. |
| R9 | Compilación de Windows imposible desde la nube (MSVC). | Cierta | Medio | CI en GitHub Actions `windows-latest` + pruebas en tu PC (§11). |
| R10 | Migraciones de config mal hechas rompen instalaciones. | Media | Alto | Esquema versionado, tests de fixtures por versión, `.bak` + `.corrupt`. |
| R11 | *Prompt injection* lleva a acciones peligrosas. | Media | Alto | §5.11 y §5.13. |
| R12 | *Overengineering* del Core antes de tener un Bubble que se sienta bien. | Media | Alto | M1 implementa solo el Core mínimo que el Bubble necesita. |

---

## 8. Estructura de carpetas propuesta

```text
astra/
├── Cargo.toml                     workspace + perfiles (core: unwind · hook: abort)
├── package.json                   workspace npm (una sola versión del producto, ver scripts/version)
├── THIRD_PARTY_NOTICES.md         MIT de Coucou + resto de dependencias
├── docs/
│   ├── ASTRA_ARCHITECTURE.md      este documento
│   ├── adr/                       decisiones (0001-repo-nuevo.md, 0002-ui-framework.md, …)
│   └── dev/                       compilar, probar, depurar
├── crates/
│   ├── astra-app/                 binario astra.exe: arranque Tauri, comandos, ventanas
│   │   ├── src/main.rs, lib.rs
│   │   ├── src/commands/          surface.rs, settings.rs, intents.rs (finos: delegan en el Core)
│   │   ├── capabilities/          permisos por ventana
│   │   └── tauri.conf.json
│   ├── astra-core/                sin dependencias de Tauri → testeable en CI
│   │   ├── lifecycle/  bus/  state/  config/ (schema + migrations/)  storage/
│   │   ├── permissions/  secrets/  logging/  i18n/
│   │   ├── presenter/             reglas, actividades, arbitraje
│   │   └── display/               DisplayModeManager (lógica, sin ventanas)
│   ├── astra-events/              catálogo de topics y payloads (+ export ts-rs)
│   ├── astra-platform/            Win32/WinRT: window, monitors, dpi, input, power, session, clipboard
│   ├── astra-services/            media/, system/, clipboard/, notifications/, agents/claude_code/, ai/
│   └── astra-hook/                relé de Claude Code (portado de Coucou)
├── ui/
│   ├── packages/
│   │   ├── tokens/                tokens.json → CSS / TS / Rust
│   │   ├── motion/                muelles, scheduler, presets, reduced motion
│   │   ├── components/            AstraButton, AstraToggle, … (solo los que hagan falta)
│   │   ├── i18n/                  cargador ICU + fallback
│   │   └── bridge/                IPC tipado (tipos generados)
│   ├── surface/                   index.html + bodies/bubble/ + bodies/notch/
│   └── settings/                  app de Settings
├── locales/                       en-US.json, es-ES.json, … (compartidos Rust/TS)
├── assets/                        icono y marca de ASTRA (propios)
├── scripts/                       versión única, generación de tokens/tipos
└── .github/workflows/             ci.yml (windows-latest: fmt, clippy, tests, build), release.yml
```

Regla: `astra-core` y `astra-events` no dependen de Tauri ni de Win32 → sus tests corren en cualquier CI, incluido este entorno.

---

## 9. Estrategia de migración desde Coucou

1. **Repo nuevo** con la estructura de §8 y `THIRD_PARTY_NOTICES.md`.
2. **Portar en este orden**, cada paso en su commit con cabecera de atribución: `platform/windows.rs` (funciones listadas en §4) → patrón `PollGate` → `secrets.rs` → `hook/` + `pipe.rs` (cuando llegue la fase de agentes) → `hooks.rs` → `anim.ts` como semilla de `motion`.
3. **No portar**: nada de `mochi/`, `upload/`, `views/`, `island.ts`, sonidos, iconos, `vite.config.ts` (plugin de sonidos), `SYSTEM_PROMPT`.
4. Cada pieza portada se adapta a: Event Bus en vez de `emit` directo, i18n en vez de cadenas, `tracing` en vez de `log::line`, errores tipados en vez de `String`.
5. Ningún dato de usuario de Coucou se migra (son productos distintos; `fr.louisraille.coucou` no se toca).

---

## 10. Primer milestone

### 10.1 M0.5 — Spikes (desechables, 1–3 días cada uno)

| Spike | Pregunta | Criterio de decisión |
|---|---|---|
| **S1 · Arrastre** | ¿Cómo se mueve el Bubble entre posiciones y monitores con física real sin *jitter*? | ≤ 1 frame perdido por segundo de arrastre a 60 Hz, a 100 % y 150 %, cruzando monitores de DPI distinto; snap estable sin "teletransporte". |
| **S2 · Proximidad** | ¿Cómo sabemos que el cursor se acerca a una zona sin coste en reposo y sin robar clics? | CPU media en reposo < 0,1 % durante 10 min (Process Explorer/`typeperf`); latencia de *peek* < 100 ms; cero clics interceptados fuera de la forma. |
| **S3 · Material** | ¿Mica/Acrylic real o "vidrio sólido"? | Sin regresión de S1 y aspecto aprobado por ti en capturas lado a lado. |

Resultado de cada spike: una ADR en `docs/adr/` con medidas, y el código del spike se borra.

### 10.2 M1 — "Bubble vertical slice"

**Objetivo**: el recorrido de la spec §124 de principio a fin, sintiéndose premium, sobre un Core mínimo pero con la forma definitiva.

**Incluye:**

- Core mínimo: ciclo de vida, instancia única, rutas `%LOCALAPPDATA%\ASTRA`, `tracing`, config `general` + `appearance` + `motion` + `state/surface.json` con `schemaVersion` y una migración de prueba, Event Bus + StateStore, bandeja (Abrir · Salir) localizada.
- i18n con `en-US` y `es-ES` y detección automática.
- Tokens (tema Dark) y paquete `motion` con presets Full/Reduced.
- `platform`: monitores (identidad estable, cambios por mensaje), DPI, ventana no activable, click-through, entrada según S1/S2.
- DisplayModeManager con un solo modo (Bubble) pero la interfaz preparada para dos.
- **Bubble** (gota en el borde superior, ADR 0003/0004): oculto → emerge con la proximidad bajo el cursor → lo sigue por el borde de cualquier monitor → hover → clic → panel tipo notch donde se hizo clic → cierre; se oculta en pantalla completa.
- Una Actividad de prueba (p. ej. "reloj" o *mock* de medios) para validar morphing de contenido — sin servicios reales todavía.
- CI `windows-latest`: `cargo fmt --check`, `clippy -D warnings`, tests de `astra-core`, `tsc`, build.

**No incluye**: Notch, Settings, servicios reales (medios, notificaciones, sistema), IA, automatizaciones, plugins, backups, sonidos.

**Criterios de aceptación** (revisión de la spec §125 antes de seguir):

| Área | Criterio |
|---|---|
| Rendimiento | Reposo: CPU < 0,1 % de media en 10 min, sin `requestAnimationFrame` vivo. Memoria: medir y documentar la línea base (hipótesis: ≤ 150 MB de memoria privada sumando los procesos WebView2). |
| Motion | 60 fps estables durante hover/expand/drag en 60 Hz; sin parpadeos al morphing; *reduced motion* respetado. |
| Windows | No roba el foco, no aparece en Alt-Tab ni en la barra de tareas, no intercepta clics fuera de su forma. |
| Multimonitor/DPI | Probado en 100 %, 125 %, 150 %, 200 %, monitor vertical, cambio de principal, desconexión en caliente, suspensión y reanudación. |
| Persistencia | Tras reiniciar, el Bubble vuelve a su monitor/posición; con el monitor ausente, aparece en el principal en la posición proporcional. |
| Robustez | Config corrupta → se aparta, se avisa, no se pierde nada más; matar el renderer de WebView2 no mata el Core (o queda documentado qué hace Tauri). |
| Código | Tests de bus, config/migraciones, máquina de presencia, física (muelle determinista), geometría de snap y proyección de monitores. |

**Commits previstos** (orientativo):

```text
chore: scaffold workspace, CI on windows-latest, third-party notices
feat(core): lifecycle, paths and structured logging
feat(core): versioned config store with atomic writes and migrations
feat(core): event bus and state store
feat(i18n): locale detection, fallback chain, en-US and es-ES
feat(platform): monitors with stable ids, DPI and display-change events
feat(platform): non-activating surface window and click-through (adapted from Coucou)
feat(ui): design tokens and motion package (springs adapted from Coucou)
feat(bubble): presence state machine (hidden/peek/hover/expanded/interactive)
feat(bubble): drag, inertia and snap
feat(bubble): persistence and monitor recovery
feat(display): hide surface in fullscreen
docs: M1 review — measurements and findings
```

---

## 11. Entorno de desarrollo y cómo trabajaremos

- **Compilar y probar ASTRA requiere Windows** (MSVC, WebView2). Desde esta sesión puedo escribir código, ejecutar tests de `astra-core`/`astra-events` y el `tsc`/tests del front, pero **no** compilar ni ejecutar `astra.exe`.
- Propuesta: repositorio en GitHub con CI en `windows-latest` (compila y prueba en cada push) + pruebas manuales en tu PC (`npm run tauri dev`) siguiendo una checklist por milestone. Tu carpeta `Desktop\Astra` sería la copia de trabajo del repo.
- Requisitos en tu PC: Rust (rustup, toolchain MSVC), Node 20+, Visual Studio Build Tools con "Desarrollo para el escritorio con C++", WebView2 (incluido en Windows 10/11), Git.
- El análisis de Coucou se hizo sobre una copia en la nube; **no es necesario** clonarlo en tu PC.

---

## 12. Decisiones

**Tomadas (5 oct 2026):**

| # | Decisión | Resultado |
|---|---|---|
| D-1 | Framework de UI | **SolidJS** + TypeScript + Vite. |
| D-2 | Primer cuerpo | **Bubble** (M1). El Notch llega en la fase 3. |
| D-4 | Windows mínimo | **Solo Windows 11** (22H2+ recomendado para Mica). Se elimina el soporte *best effort* de Windows 10: menos matriz de pruebas y APIs de DWM disponibles siempre. |
| D-5 | Alojamiento y CI | **GitHub privado** + Actions `windows-latest` (compila y prueba en cada push); pruebas manuales en tu PC. |

**Pendientes:**

| # | Decisión | Opciones | Recomendación |
|---|---|---|---|
| D-3 | Empaquetado / identidad | NSIS+MSI sin identidad · MSIX · paquete *sparse* | Empezar sin identidad; decidir antes de la fase 5 (notificaciones de terceros dependen de ello). |
| D-6 | Identificador de la app | p. ej. `app.astra.desktop` o un dominio tuyo invertido | Un dominio que controles; no se puede cambiar sin migración (Credential Manager, AppData). |
| D-7 | Firma de código | Más adelante · desde la primera beta pública | Antes de cualquier distribución fuera de tu PC. |

---

## 13. Checklist de licencia (Coucou, MIT)

- [ ] `THIRD_PARTY_NOTICES.md` con el texto MIT y `Copyright (c) 2026 Louis Raillé`.
- [ ] Cabecera de atribución en cada archivo con código adaptado.
- [ ] Ningún activo de `LICENSE-ASSETS.md`: nombre Coucou/Mochi, personaje, iconos, sonidos, imágenes, prototipo.
- [ ] Ningún texto de producto de Coucou (prompts, descripciones, mensajes).
- [ ] *Settings → Acerca de* muestra las licencias de terceros.

---

## Anexo A — Fuentes

- Coucou: <https://github.com/Louis-CFM/coucou> (commit `7fc0fd8`), `LICENSE`, `LICENSE-ASSETS.md`.
- Tauri — `WebviewWindowBuilder` (aviso de *deadlock* en Windows): <https://docs.rs/tauri/latest/tauri/webview/struct.WebviewWindowBuilder.html>
- `window-vibrancy` (versiones y avisos de rendimiento): <https://github.com/tauri-apps/window-vibrancy>
- Notification listener (capacidad y manifiesto de paquete): <https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener>
- `GlobalSystemMediaTransportControlsSessionManager`: <https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager>
- Formatos de portapapeles (exclusión de historial/monitorización): <https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats>
- `QUERY_USER_NOTIFICATION_STATE`: <https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state>
- PresentMon (privilegios ETW): <https://github.com/GameTechDev/PresentMon>
- `prefers-reduced-motion`: <https://developer.mozilla.org/docs/Web/CSS/Reference/At-rules/@media/prefers-reduced-motion>

## Anexo B — Glosario

- **Actividad**: unidad de información que el Presenter decide mostrar (música, descarga, agente…), con prioridad, contenido, acciones y motivo.
- **Cuerpo (Body)**: una forma de presentar ASTRA (Bubble, Notch…). Solo pinta Actividades y emite Intenciones.
- **Intención**: acción pedida desde la UI (`media.toggle`), validada por el Core.
- **Superficie (Surface)**: la ventana del sistema que aloja el cuerpo activo.
- **Spike**: experimento desechable para responder una pregunta técnica con medidas.
- **ADR**: registro de una decisión de arquitectura, con contexto y alternativas.
