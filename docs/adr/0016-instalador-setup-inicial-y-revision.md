# ADR 0016 — Ronda F: instalador con sus requisitos, configuración inicial y revisión

- Estado: aceptada (9 oct 2026). Plan y registro: [`docs/dev/plan-ronda-f.md`](../dev/plan-ronda-f.md).
- Contexto: Jose pidió un instalador que instale los requisitos y después la app, todo seguido; la primera vez que se abre ASTRA, un setup corto (idioma, recomendando el del PC, y unas pocas pantallas básicas; el resto desde Ajustes); y revisar todo en busca de errores. Las licencias quedan para cuando la app esté acabada.
- Decisiones de Jose: pantallas **Gota o notch, Funciones, Iniciar con Windows y tema, Conectar una IA**; **WebView2 dentro del instalador**; el setup **solo en instalaciones nuevas**; probarlo en su PC como un PC nuevo y desinstalar al acabar.

## Qué necesita ASTRA para funcionar (F-1, F-2)

| Requisito | Cómo llega |
|---|---|
| **WebView2** | Viene con Windows 11 (y con Windows 10 desde 2018). Si falta, el instalador lo instala **antes** que ASTRA con el bootstrapper de Microsoft que lleva dentro (`embedBootstrapper`, +1,8 MB; necesita internet solo si falta). Si ya está, se salta. |
| **Runtime de C++** | Dentro de los ejecutables. `astra.exe` ya lo enlazaba estático (tauri-build). **`astra-hook.exe` (el relé de los agentes) importaba `VCRUNTIME140.dll`**: en un PC sin el Redistributable los hooks de Claude Code/Codex/Cursor no habrían arrancado. Ahora enlaza `libvcruntime` estático (`static_vcruntime`, como tauri-build); comprobado con su tabla de importaciones. El UCRT es parte de Windows 10/11. |
| Nada más | Node, Rust o .NET son para compilar, no para usar. No se instala nada que ASTRA no use. |

Sin `vc_redist` aparte: pide administrador (el instalador es por usuario) y pesa 25 MB.

## El instalador

- NSIS de Tauri, por usuario, en `%LOCALAPPDATA%\ASTRA` (sin administrador). Configuración solo para Windows en `crates/astra-app/bundle/windows.json` (Linux sigue con AppImage/deb/rpm).
- **Español e inglés** (elige el de Windows; si no es ninguno, inglés), con la imagen lateral y la cabecera de ASTRA (`bundle/nsis/*.bmp`, hechas del logo).
- Página final: "Ejecutar ASTRA" y "Crear acceso directo en el escritorio". Si ASTRA está abierto al instalar o desinstalar, ofrece cerrarlo.
- Desinstalar quita el programa, los accesos, la entrada de "Aplicaciones instaladas" y "Iniciar con Windows". **Tus datos se quedan** (ajustes, estado, registros, copias y claves), salvo que se marque **"Eliminar los datos de aplicación"**:
  - la plantilla de Tauri solo borraba la carpeta de WebView2 (`%LOCALAPPDATA%\io.github.jgr-ry.astra`);
  - ahora además se ejecuta `astra --uninstall-data` desde una copia temporal (`bundle/nsis/hooks.nsh`), con ASTRA ya cerrado: olvida las claves de ASTRA del Administrador de credenciales (`ASTRA/*`) y borra `config`, `state`, `logs` y `backups`;
  - el relé (`bin`) **se queda** si Claude Code, Codex o Cursor siguen apuntando a él (borrarlo rompería todos sus hooks); no se toca ningún archivo de esas herramientas. Al actualizar no se borra nada.
- Sin firma de código: SmartScreen avisa la primera vez ("Windows protegió tu PC" → Más información → Ejecutar de todas formas). Un certificado cuesta dinero: fuera de esta ronda.
- `tools\dev\installer.cmd` hace un instalador de prueba en el PC y deja en `.astra-dev\installer` el script NSIS generado y copias de los programas (para revisarlos).

## La configuración inicial (F-3, F-7, F-9)

- Ventana propia, como Ajustes (Mica, tema), 760 × 600, centrada. La gota es pequeña y se cierra al salir el ratón: no sirve para un asistente de varios pasos.
- Pasos: **Idioma → Gota o notch → Funciones → Iniciar con Windows y tema → Conectar una IA (opcional) → Listo**. Atrás / Siguiente; **"Saltar la configuración"** en todos (lo no tocado queda por defecto).
- **Idioma**: el de Windows (`GetUserPreferredUILanguages`; en Linux, `LANG`), "Recomendado · es el idioma de tu Windows". Con Windows en un idioma que ASTRA no tiene, recomienda inglés y lo dice. Cambia la ventana al momento (también su título).
- **Funciones**: los interruptores de Ajustes › Funciones, con su explicación; Notificaciones pide el permiso de Windows al encenderla. Móvil y Notificaciones vienen apagadas.
- **Iniciar con Windows**: casilla sin marcar de serie (nada cambia en Windows sin pulsarlo). Tema: Sistema / Claro / Oscuro, al momento.
- **IA**: las mismas filas de Ajustes (Conectar con un clic donde se puede, o pegar la clave). La clave la guarda Rust en el Administrador de credenciales; la página nunca la ve. Si ya hay claves guardadas, salen como conectadas.
- **Listo**: cómo se usa (gota o notch) y "Abrir Ajustes" / "Empezar". Al empezar, la ventana se cierra y la gota sale a saludar.
- Cada elección se guarda en el momento, con los mismos comandos que Ajustes. La ventana tiene su capability con **solo** lo que llama (probado con las otras dos ventanas en `commands.test.ts`).
- **Quién la ve**: `state/setup.json`. La primera vez que corre esta versión: si ya había ajustes de ASTRA, se apunta como hecha y no sale nunca; si no, sale hasta que se acaba o se salta (aunque se cierre la ventana a medias). Ajustes › General › "Configuración inicial" › "Repetir".

## Revisión (fase 4)

Cinco lecturas por áreas (móvil/LocalSend; archivos, Hoy y avisos; Windows nativo; interfaz; empaquetado y permisos). Cada hallazgo se comprobó en el código antes de tocarlo; los arreglados están en `docs/dev/QA.md` (defectos 88–108) con su prueba. Lo más serio:

- Ajustes podía **bloquearse** al abrirse (el tema se leía con un lock tomado a través de `build()`, que espera al hilo principal).
- Un llavero bloqueado al arrancar (Linux) **congelaba la gota**: el almacén de secretos ahora lo lee un hilo cada vez y los demás toman la última respuesta.
- El relé necesitaba el runtime de C++ (arriba).
- Móvil: cada conexión al enviar se comprueba contra la huella anunciada **antes** de escribir nada; límites de tamaño, tiempo y conexiones al recibir; `.part` que nunca quedan; dos archivos con el mismo nombre nunca se pisan.
- Hoy: un calendario que falla una vez ya no borra sus eventos ni sus avisos.

## Fuera de esta ronda

Licencias (Jose: "ya lo iremos viendo cuando acabemos la app"), firma de código, MSI, Microsoft Store, instalar Claude Code u otras apps, más idiomas.
