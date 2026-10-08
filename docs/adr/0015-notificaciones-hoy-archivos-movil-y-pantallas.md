# ADR 0015 — Ronda E: notificaciones de una en una, temporizador, sonido por app, archivos, Hoy, móvil con LocalSend, el notch en varias pantallas y versiones públicas

- Estado: aceptada (8 oct 2026). Plan y registro: [`docs/dev/plan-ronda-e.md`](../dev/plan-ronda-e.md).
- Contexto: Jose pidió una ronda de calidad de vida: notificaciones rehechas (que salte solo la nueva, la lista en la gota, pulsar para abrir), que el clic en el notch abra la música si suena, temporizador/pomodoro, batería Bluetooth, capturas con texto, volumen por app, móvil ↔ PC con LocalSend (activable), próximo evento, el tiempo, descargas terminadas, el notch en las pantallas que elija, "qué hay de nuevo" tras actualizar, y publicar versiones y medir el rendimiento.
- Decisiones de Jose: **un notch en cada pantalla elegida**; **repositorio público solo para las versiones**.

## Dónde vive cada cosa (E-1, E-2)

- Páginas nuevas de la gota: **Temporizador**, **Sonido**, **Archivos**; **Hoy** sustituye a Reloj (misma id `clock`, así el orden guardado de cada uno se respeta). Una página nueva aparece junto a su vecina por defecto en un orden guardado (`complete()` la inserta tras su predecesora).
- Vistas que no son páginas: **notificación que llega** (`arrived`), **archivo que llega** (`fileArrived`), **móvil** (`phone`) y **novedades** (`whatsNew`). Prioridad al abrir: permiso/pregunta de un agente → móvil esperando respuesta → novedades → nota de una automatización → las páginas del usuario.
- Clic en la gota cerrada: la música si está sonando (Ajustes › Gota › "Al pulsar": la música / la primera página).

## Notificaciones

- Al llegar una: la gota se abre en esa sola (Abrir · × · "Ver todas (N)"), o en la lista, o no se abre (Ajustes › Avisos). La lista va agrupada por app con su icono, número, silenciar y borrar; los grupos largos se pliegan.
- **Abrir la app de una notificación**: Windows no deja activar el aviso original. ASTRA abre `shell:AppsFolder\<AUMID>` **solo si ese AUMID está en la lista de Inicio** (nunca una ruta `shell:` arbitraria) y quita el aviso de ASTRA y de Windows, como hace Windows al pulsarlo.

## Temporizador

- Estado en Rust (`astra-core::timer`, testeado): una cuenta atrás (de 1 s a 24 h). Sigue con la gota cerrada y tras reiniciar (`state/timer.json`). Al acabar: la gota se abre, suena y la página dice "Otra vez". El notch enseña el tiempo con un anillo.
- **Sin pomodoro**: lo hubo (concentración, descansos, No molestar mientras dura) y se quitó a petición de Jose el mismo día, antes de publicar 0.2.0: no le era útil. Un `state/timer.json` de esas compilaciones se lee igual (una ronda en marcha sigue como cuenta atrás; una ronda esperando se descarta) y los campos `pomodoro`/`focusQuiet` de `general.json` se ignoran.

## Sonido por app

- Windows: sesiones de Core Audio (`IAudioSessionManager2` → `ISimpleAudioVolume`) agrupadas por programa, en un hilo MTA propio; el micro con `IAudioEndpointVolume` de captura. Linux: `pactl`. Se lee una vez por segundo **solo con la página abierta**.

## Batería Bluetooth: fuera (E-8)

- La sonda en el PC de Jose (propiedad en caché `{104EA319-…} 2`, la que enseña Configuración) no devolvió batería para su DualSense: Windows no la tiene. Sin dispositivo que la dé, no se añade una función que no se puede comprobar.

## Archivos

- Carpetas: `FOLDERID_Screenshots` y `FOLDERID_Downloads` con `KF_FLAG_DONT_VERIFY` (la de Capturas puede no existir aún: se vuelve a mirar cada minuto); Linux: las carpetas XDG.
- Avisos del propio sistema (`ReadDirectoryChangesW` / inotify por la crate `notify`), sin sondeo. Un archivo nuevo se toma **cuando su tamaño deja de cambiar** (una captura se crea vacía y se escribe después: comprobado en el PC); se ignoran parciales de navegadores (`.crdownload`, `.part`…), ocultos y de sistema.
- **Texto de una captura**: `Windows.Media.Ocr` funciona sin paquete (comprobado en es-ES); se lee en el PC y va al portapapeles.
- **Arrastrar fuera**: el arrastre del propio shell (`SHDoDragDrop` con el `IDataObject` de `BHID_DataObject`) en el hilo de la interfaz: cae en cualquier app como desde el Explorador. La crate `drag` usaba otra versión de `windows`: se hizo propio.
- Los programas solo se muestran en su carpeta, nunca se abren desde aquí. Lista en `state/recent.json`.

## Hoy

- **Tiempo**: Open-Meteo (gratis para uso no comercial, sin clave), con la ciudad elegida en Ajustes (búsqueda por su geocodificación). Solo se envían sus coordenadas, nunca la ubicación del PC. Crédito "Datos del tiempo de Open-Meteo.com" junto al tiempo (CC BY 4.0). Cada 30 minutos (×4 con ahorro de batería), nada con el PC suspendido.
- **Calendario**: hasta 3 enlaces iCal privados (Google "Dirección secreta en formato iCal", Outlook "Publicar un calendario"…). El enlace es una credencial: lo comprueba Rust (solo `https`/`webcal`, como mucho 8 MB, que sea un calendario) y va al Administrador de credenciales; la página solo recibe el nombre del calendario. Lectura cada 15 minutos con `rrule` + `chrono-tz` (excepciones, `EXDATE`, zonas IANA y de Windows; testeado). Aviso N minutos antes (sonido propio) y "en 8 min" en el notch.

## Móvil ↔ PC con LocalSend (E-5)

Se habla el **protocolo v2.2 de LocalSend** (descrito en su repositorio; no se copió código de la app):

| Pieza | Cómo |
|---|---|
| Descubrimiento | Multicast `224.0.0.167:53317`, un socket por interfaz IPv4 (un socket solo envía por una). Anuncio al arrancar y al buscar (3 veces: 100, 500, 2000 ms); a un anuncio se responde por multicast y el otro se registra por HTTPS. |
| Servidor | HTTPS en el puerto 53317 (`hyper` + `tokio-native-tls`): `register`, `info`, `prepare-upload`, `upload`, `cancel`. |
| Identidad | Certificado propio autofirmado RSA-2048/SHA-256, **escrito a mano** (`astra_core::x509`, X.509 v3 mínimo) y firmado por CNG en Windows (clave sin nombre: nada queda en el almacén de claves) u OpenSSL en Linux. No se usa `CertCreateSelfSignCertificate`: pregunta al proveedor por defecto y en el PC de Jose abrió el diálogo de "Tarjeta inteligente". La clave privada (PKCS#8) va al almacén de secretos; el certificado, que es público, a `state/phone-cert.der`. Huella = SHA-256 del certificado en hex mayúsculas. |
| TLS | El del sistema, como el resto de ASTRA (sin `ring`, que no compila en la comprobación cruzada). En Windows se limita a **TLS 1.2**: Schannel firma TLS 1.3 con RSA-PSS, que una clave importada así no puede. |
| Enviar | Primero `register`: la huella del certificado que contesta debe ser la que el móvil anunció, **antes** de ofrecerle ningún nombre de archivo. native-tls no deja fijar el certificado durante el saludo (LocalSend sí lo hace); por eso se comprueba en la primera respuesta, y otra vez en la de la oferta. Se presenta el certificado propio (LocalSend 1.18 lo exige). |
| Recibir | Tarjeta **Aceptar / Rechazar** (60 s; sin respuesta, se rechaza). PIN opcional (4–12 cifras, en el almacén de secretos; 3 fallos y esa dirección espera un minuto). Un envío a la vez. Nombres limpiados (sin rutas, sin caracteres que Windows no admite, sin nombres reservados), sin pisar nada ("foto (1).jpg"), nunca más bytes de los anunciados, SHA-256 comprobado si viene. Se guarda en `Descargas\ASTRA`, **nunca se abre**, y en Windows se marca como descargado de internet (`Zone.Identifier`, ZoneId=3). |
| Mensajes | Un "archivo" de texto con la vista previa: se enseña en la gota (Copiar, y Abrir si es un enlace https), nada más. |

- Apagado de serie: apagado no hay ningún socket abierto. La primera vez, el Firewall de Windows pregunta si ASTRA puede usar la red (lo responde el usuario).
- Si LocalSend está abierto en el mismo PC, el puerto está ocupado: Ajustes › Móvil lo dice.
- iPhone: LocalSend solo recibe y anuncia con la app delante (límite de iOS).
- Probado contra el núcleo de LocalSend 1.18.2 (su CLI) en los dos sentidos (Linux): descubrimiento, huella, aceptar, rechazar, mensaje y archivos idénticos. En Windows, la sonda (`probe.cmd`) comprueba en local el certificado, un servidor y un cliente con él.

## El notch en varias pantallas (E-9)

- Ajustes › Gota › Pantalla: **Principal**, **La del ratón** o **Las que elija** (con más de una pantalla, Windows). Las pantallas se recuerdan por su ruta de dispositivo (estable entre arranques).
- La gota (la ventana con la página web) vive en la pantalla elegida donde está el ratón; en cada una de las demás elegidas, **Rust dibuja el notch en reposo** en una ventana nativa pequeña (capa con alfa, sin web view, clic a través, nunca activa), que solo se redibuja si cambia una pantalla o hay una app a pantalla completa delante. Al pasar a otra pantalla la copia se quita un instante después, mientras sale el notch de verdad (sin parpadeo). Un WebView2 por pantalla habría costado decenas de MB cada uno.

## Novedades y versiones (E-10)

- `state/version.json` guarda la última versión vista. Tras actualizar (o al venir de 0.1, que no lo guardaba), la gota sale una vez con "Novedades de ASTRA x.y" (textos en los catálogos, `whatsNew.v0_2_0.*`). Una instalación nueva no dice nada.
- Versión **0.2.0**. Se publica en el repositorio **público `jgr-ry/astra-releases`** (solo instaladores, firma y `latest.json`; el código sigue privado) con `tools\release\publish.cmd`, que compila y firma **en el PC** (la clave privada no sale de él; la contraseña se pide cada vez y solo vive en la memoria de esa ventana). El actualizador de 0.2.0 busca allí.

## Rendimiento

- `tools\dev\perf.cmd` mide CPU y memoria de ASTRA y sus procesos de WebView2 durante un rato. En el PC de Jose, en reposo con 0.2.0: **0,11 % de CPU** del PC (16 núcleos) y **264 MB de memoria privada** (ASTRA + 7 procesos de WebView2; working set 488 MB). Lo nuevo no sondea en reposo: carpetas y red por avisos del sistema; el sonido, solo con su página abierta; el tiempo y el calendario, cada 30 y 15 minutos; las copias del notch, una imagen fija.

## Fuera de esta ronda

Bandeja general de archivos, texto seleccionado → IA, varias conversaciones, contador de FPS, cambiar la salida de audio, LocalSend con el iPhone en segundo plano, elegir pantalla en Wayland, texto de capturas en Linux, enviar al móvil con PIN, batería Bluetooth.
