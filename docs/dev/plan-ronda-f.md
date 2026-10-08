# Plan — undécima ronda (ronda F): instalador, configuración inicial y revisión

> Estado: **terminado** (9 oct 2026; registro al final). Jose eligió: setup con Idioma → Gota o notch → Funciones → Iniciar con Windows y tema → Conectar una IA → Listo; WebView2 dentro del instalador (`embedBootstrapper`); el setup solo en instalaciones nuevas (+ botón en Ajustes); prueba en su PC como un PC nuevo y desinstalar al acabar. Licencias: fuera de esta ronda (Jose: "ya lo iremos viendo cuando acabemos la app").

## Qué pidió Jose

Un instalador que instale los requisitos y después la app, todo seguido; la primera vez que se abre ASTRA, un setup corto: idioma (recomendando el que tiene el PC) y unas pocas pantallas básicas, y el resto ya desde Ajustes. Revisar todo en busca de errores y arreglar lo que se pueda.

## Investigado (9 oct 2026)

| Pieza | Qué hay | Fuente |
|---|---|---|
| Requisitos de ASTRA en Windows | Solo **WebView2** (viene con Windows 11 y con Windows 10 desde abril de 2018). Nada de Node, Rust ni .NET: eso es para compilar, no para usar | Doc de Tauri "Windows Installer" |
| Runtime de C++ | `astra.exe` lo lleva dentro: tauri-build 2.7 enlaza `libvcruntime.lib` estático por defecto (`build > windows > staticVCRuntime`, true). **`astra-hook.exe` no** (crate aparte, sin tauri-build): por defecto Rust lo enlaza a `VCRUNTIME140.dll` → en un PC sin el Redistributable el relé de Claude Code no arrancaría | Código de tauri-build 2.7 (`static_vcruntime.rs`); a confirmar con la tabla de importaciones (fase 0) |
| Instalador actual | NSIS de Tauri, por usuario (sin admin), en `%LOCALAPPDATA%\ASTRA`; WebView2 por defecto `downloadBootstrapper` (lo descarga si falta, en silencio); en inglés solo | `tauri.conf.json`, esquema de la CLI 2.12.1 |
| Opciones de WebView2 | `downloadBootstrapper` (0 MB, internet), `embedBootstrapper` (+1,8 MB, internet si falta), `offlineInstaller` (+127 MB, sin internet), `fixedRuntime` (+180 MB, sin parches de Windows) | Doc de Tauri |
| Plantilla NSIS de Tauri | Instala WebView2 **antes** que la app; página final con "Ejecutar ASTRA" y "Acceso directo en el escritorio"; cierra ASTRA si está abierto; al desinstalar quita el ejecutable, los accesos y la clave `Run` "ASTRA" (la misma que usa ASTRA para iniciar con Windows), y `RMDir` **sin /r** (tus datos se quedan). La casilla "Borrar datos de la aplicación" borra `%LOCALAPPDATA%\io.github.jgr-ry.astra` (lo de WebView2), **no** `config`, `state`, `logs` ni `backups` de ASTRA ni sus claves del Administrador de credenciales | `installer.nsi` de Tauri (rama dev); a confirmar con el que genera la 2.12.1 (fase 0) |
| Idiomas del instalador | `nsis.languages` (un instalador multilenguaje; elige el de Windows y, si no está, el primero) | Esquema de la CLI |
| Primer arranque | ASTRA ya distingue instalación nueva de actualización (`general.json` existe o no) y ya resuelve el idioma de Windows (`GetUserPreferredUILanguages` → `es-ES`/`en-US`). No hay setup | `lib.rs`, `i18n.rs` |
| Firma de código | Sin certificado, SmartScreen avisa al abrir el instalador ("Windows protegió tu PC" → Más información → Ejecutar de todas formas). Un certificado cuesta dinero: fuera de esta ronda | — |

## Fases (riesgo primero; cada una: tests en la nube → `check.cmd` en el PC → prueba en vivo)

| # | Fase | Tamaño | Verificación |
|---|---|---|---|
| 0 | **Sondas**: compilar un instalador en el PC (`tools\dev\installer.cmd`, nuevo, sin firmar); leer el `installer.nsi` que genera la 2.12.1; sacar `astra.exe` y `astra-hook.exe` del instalador y mirar qué DLL importan | S | `.astra-dev\installer.log`, tabla de importaciones |
| 1 | **Instalador**: WebView2 según la respuesta de Jose; español e inglés; imágenes de ASTRA (cabecera y lateral); `astra-hook.exe` sin dependencia del runtime de C++ (si la fase 0 lo confirma); al desinstalar con "Borrar datos", también los datos y claves de ASTRA (`astra.exe --forget-everything` antes de borrar los archivos) | M | instalador generado; instalar, abrir, desinstalar en el PC |
| 2 | **Setup (Rust)**: ventana `setup` (como Ajustes, Mica), se abre en una instalación nueva, `state/setup.json` al acabar, comandos con su capability; botón "Repetir la configuración inicial" en Ajustes | M | cargo test, en vivo |
| 3 | **Setup (pantallas)**: Idioma (el detectado, "Recomendado · es el de tu Windows", cambia al momento) → pantallas elegidas por Jose → Listo ("mira arriba"). Atrás / Siguiente / Saltar; lo saltado queda por defecto | M | vitest, Linux (Xvfb, HOME nuevo), Windows |
| 4 | **Revisión**: agentes de lectura por áreas (móvil/LocalSend, archivos-Hoy-avisos, Windows nativo, interfaz, empaquetado y permisos) → cada hallazgo comprobado a mano → arreglo con test → QA.md | L | defectos en QA.md, tests nuevos |
| 5 | **En vivo**: Windows: instalar con el instalador nuevo como si fuera un PC nuevo (tu configuración apartada con copia y devuelta al final), setup completo, desinstalar; Linux: setup con HOME nuevo | M | capturas, ajustes comparados con la copia |
| 6 | ADR 0016, QA, README (cómo instalar), M2, estado del proyecto | S | — |

## Decisiones

| # | Decisión | Elegido | Por qué |
|---|---|---|---|
| F-1 | Qué instala el instalador | WebView2 si falta y ASTRA; nada más | Son los únicos requisitos reales; no instalar lo que no se usa |
| F-2 | Runtime de C++ | Dentro de los ejecutables (estático), no un `vc_redist` aparte | El `vc_redist` pide admin (el instalador es por usuario) y pesa 25 MB |
| F-3 | Dónde va el setup | Ventana propia centrada, como Ajustes | La gota es pequeña y se cierra al salir el ratón |
| F-4 | Idiomas | Los que tiene ASTRA (español, inglés); con Windows en otro idioma recomienda inglés | No hay más catálogos |
| F-5 | Versión | Sigue 0.2.0 (no publicada) | Nadie la tiene aún |
| F-6 | Licencias | Fuera | Jose: al acabar la app |
| F-7 | Pantallas del setup | Idioma → Gota o notch → Funciones → Iniciar con Windows y tema → Conectar una IA (opcional) → Listo | Elegido por Jose |
| F-8 | WebView2 | `embedBootstrapper` (+1,8 MB; internet solo si falta) | Elegido por Jose |
| F-9 | Quién ve el setup | Solo instalaciones nuevas; "Repetir la configuración inicial" en Ajustes | Elegido por Jose |
| F-10 | Prueba en el PC de Jose | Instalar como PC nuevo (su configuración apartada con copia), setup, desinstalar, devolver su configuración | Elegido por Jose |

## Siempre / Nunca

- Siempre: textos en los dos idiomas; el setup se puede saltar; nada cambia la configuración de Windows sin que se pulse (iniciar con Windows es una casilla); copia de los ajustes de Jose antes de probar y devolverlos al final.
- Nunca: instalar programas que ASTRA no necesita; descargar desde fuera de Microsoft/Tauri; pedir claves en el setup sin que se pulse "Conectar"; borrar datos al desinstalar sin la casilla marcada.

## Fuera de esta ronda

Licencias, firma de código (SmartScreen), instalador MSI, Microsoft Store, instalar Claude Code u otras apps, más idiomas.

## Progreso

| Fase | Estado | Commit |
|---|---|---|
| 0 Sondas | ✅ instalador hecho en el PC; `installer.nsi` de la 2.12.1 leído; `astra-hook.exe` importaba `VCRUNTIME140.dll` | 944b1ae |
| 1 Instalador | ✅ WebView2 dentro, español e inglés, imágenes, relé estático, "Eliminar los datos" completo | 944b1ae, 9808f81 |
| 2 Setup (Rust) | ✅ ventana, `state/setup.json`, comandos y capability, "Repetir" en Ajustes | 9979235 |
| 3 Setup (pantallas) | ✅ seis pasos; título que sigue al idioma | 9979235, e04d70d |
| 4 Revisión | ✅ defectos 88–108 de `QA.md` | 9808f81, ed8e40a, ae23759 + tests en la entrega de docs |
| 5 En vivo | ✅ Windows (instalar como PC nuevo → setup → desinstalar → datos de Jose devueltos idénticos) y Linux (HOME nuevo, "Repetir", `--uninstall-data`, LocalSend) | — |
| 6 Docs | ✅ ADR 0016, QA, README, M2, estado del proyecto | este commit |

## Registro de ejecución

- **Lo entregado**: lo del plan, sin pantallas ni requisitos de más. 255 tests de Rust y 131 de UI; clippy limpio en Linux y para Windows (Rust 1.99); `check.cmd` en el PC.
- **Desvíos**: (1) el borrado de datos al desinstalar no llama a una opción "olvidar todo" ya existente (no la había): es `astra --uninstall-data`, nuevo, ejecutado desde una copia porque el desinstalador borra el exe antes; (2) el relé se conserva si un agente lo usa, para no romper sus hooks (no estaba en el plan); (3) la revisión encontró más de lo previsto en el móvil (huella por conexión, límites) y se arregló en esta ronda.
- **Sin probar en el PC**: la casilla "Eliminar los datos de aplicación" (borraría las claves de Jose); probada en Linux. SmartScreen no salió porque el instalador se hizo en el mismo PC.
- **Para después**: licencias; firma de código; en Linux, la detección de X11 y `pactl` fuera del hilo de GTK al arrancar.
