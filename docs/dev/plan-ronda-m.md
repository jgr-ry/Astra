# Plan — Ronda M: notificaciones de verdad, varias cosas arriba, avisos al momento y un Hoy más corto

> Estado: **aprobado** por Jose (3 nov 2026, respuestas a dos rondas de preguntas). Pidió: mejorar mucho las notificaciones (el interruptor de ocultar los avisos de Windows no funciona; responder a un WhatsApp y pulsar los botones de una notificación como en Windows, y abrir la app; el logo de la app en lugar de la inicial), más cosas arriba con animación y un máximo elegible, y un Hoy con menos información.

## Decisiones

| # | Decisión | Elegido |
|---|---|---|
| M-1 | Responder y botones | Windows solo deja **leer** las notificaciones de otras apps (`UserNotificationListener`: texto, app, hora; sin acciones). El único camino es UI Automation sobre el aviso de Windows (en pantalla o en el centro de notificaciones). Jose: **probarlo primero** en su PC con un WhatsApp real (sonda); si Windows deja ver el campo y los botones, se construye (Responder, botones y Abrir app desde ASTRA, con el aviso de Windows encendido para esas apps); si no, solo Abrir app. |
| M-2 | Ocultar los avisos de Windows | Hoy solo se apagan para una app **después** de su primera notificación (la primera siempre se ve). Al encender la opción se apagan para todas las apps que Windows tiene registradas (`…\Notifications\Settings\*`), salvo las que se eligen para seguir con su aviso (M-1); se comprueba en el PC que Windows lo aplica sin reiniciar. |
| M-3 | Logo | Si Windows no da el logo (`AppInfo.DisplayInfo.GetLogo`, falla con muchas apps de escritorio), el icono de la entrada del menú Inicio con ese AUMID (`shell:AppsFolder\<AUMID>`, `IShellItemImageFactory`, como la lista de apps). La inicial solo si no hay ninguno. |
| M-4 | Cosas arriba | Hasta **N** a la vez (Ajustes, 1–3, 2 de serie) con su orden de prioridad en Ajustes; la principal en la píldora y las demás en burbujas animadas. |
| M-5 | En curso (elegidas) | Llamada en curso (app que usa el micro o la cámara + el tiempo desde que empezó, del registro de Windows), descargas en curso (archivo que crece en Descargas; check al acabar), próxima reunión (cuenta atrás desde 15 min, con Unirse), compartiendo pantalla (solo si la sonda ve que Windows lo apunta), móvil enviando o recibiendo (LocalSend, con progreso), cronómetro, batería baja de un dispositivo Bluetooth (solo los que la dan). |
| M-6 | Al momento (elegidos) | Volumen y micro silenciado (barrita al cambiarlo), Bluetooth que se conecta o desconecta, captura hecha (miniatura que vuela a Archivos), «Copiado» (solo con el historial del portapapeles encendido). Cada uno se apaga en Ajustes. |
| M-7 | Hoy | Solo hoy y los 3 días siguientes; fuera las fichas (amanecer/anochecer, UV, viento, sensación, humedad, lluvia); fuera el crédito de Open-Meteo de la página: el reconocimiento (CC BY 4.0) va en Acerca de y en la lista de componentes. |

## Fases

| # | Fase | Verificación |
|---|---|---|
| 1 | Hoy corto (M-7); notificaciones: logo (M-3), ocultar avisos para todas (M-2), sonda (árbol de UI Automation de un aviso, claves de captura de pantalla); marco de varias cosas arriba (M-4) con llamada, próxima reunión y cronómetro | tests, capturas, clippy Windows |
| 2 | Descargas en curso, móvil con progreso, batería baja; avisos al momento (M-6) | tests, capturas, clippy Windows |
| 3 | PC de Jose: sonda (M-1, compartir pantalla, avisos de Windows), `check.cmd`; según la sonda, responder y botones (M-1) y compartiendo pantalla | `probe.log`, prueba con WhatsApp |

## Siempre / Nunca

- Siempre: textos en es, en y ca; animaciones que respetan «reducir movimiento»; nada se lee ni se envía sin la función encendida; lo que sale del PC, en Privacidad.
- Nunca: escribir en otra app sin que el usuario lo pida en ese momento; inventar APIs de Windows; sondeo caro en reposo.

## Progreso

| Fase | Estado | Commit |
|---|---|---|
| 1 | hecha: Hoy corto, logo del menú Inicio, avisos de Windows ocultos para todas las apps registradas (y lista de las que lo conservan), sonda (UI Automation de un aviso, captura de pantalla), hasta 3 cosas arriba, llamada, reunión y cronómetro | 8b1ac46 |
| 2 | hecha: descargas en curso, móvil con progreso, batería Bluetooth baja; avisos al momento (volumen y micro, Bluetooth, captura, copiado) | 4c4e7ca |
| 3 | después de la revisión de Jose: varias cosas también en el notch y logo en la píldora (bc2ab11); aviso de volumen de ASTRA en lugar del de Windows (opción), llamada más robusta y sonda de la llamada, Ajustes reordenados, novedades y ADR 0023 (este commit). **Falta el PC**: sonda con un WhatsApp (responder y botones) y durante una llamada de Discord, avisos de Windows ocultos sin reiniciar sesión, compartiendo pantalla | (este commit) |
