# ADR 0006 — Notificaciones de Windows en la gota

- Estado: aceptada (2026-10-05).
- Contexto: la auditoría pide "interceptar o reemplazar" las notificaciones de Windows por las de ASTRA, de forma fluida, no intrusiva y respetando las horas de silencio del sistema. Windows no deja a una app de terceros *interceptar* las notificaciones de otras: no hay forma de quedarse con un toast antes de que Windows lo muestre.
- Lo que Windows sí permite (comprobado):
  - `UserNotificationListener` lee las notificaciones del centro de notificaciones **con el permiso del usuario** (Windows pregunta una vez; se retira en Configuración › Privacidad › Notificaciones). En una app sin paquete MSIX la lectura funciona, pero el evento `NotificationChanged` no: se sondea cada 1,5 s (10 s mientras no hay permiso).
  - El interruptor por app "Mostrar banners de notificación" vive en `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\<AUMID>` (`ShowBanner`, DWORD). Es configuración del propio usuario, por app; apagarlo no borra nada: la notificación sigue en el centro de notificaciones.
  - El silencio de Windows se lee con `ToastNotificationManager.GetDefault().NotificationMode` (No molestar / Focus y alarmas, build ≥ 23504) y `SHQueryUserNotificationState` (horas de silencio, presentación, pantalla completa).
- Decisión:
  1. **Función opcional, apagada por defecto** (Ajustes › Funciones / Avisos). Al encenderla, ASTRA pide el permiso de Windows; sin permiso no lee nada.
  2. **Mostrar, no sustituir.** Lo que llega aparece en la vista Notificaciones de la gota (icono de la app, título, texto, hace cuánto; descartar una o todas, también en Windows). Las que ya estaban al arrancar no cuentan como nuevas.
  3. **Silencio.** Con No molestar de ASTRA, o con el silencio de Windows si "Respetar el silencio de Windows" está activo (por defecto), lo que llega se guarda: la gota no se abre sola y no suena. Lo mismo para los sonidos de Claude Code e integraciones.
  4. **Ocultar los banners de Windows es otra opción, también apagada.** Si el usuario la enciende, a cada app que ASTRA muestra se le apaga `ShowBanner`, guardando antes su valor (`state\banners.json`). Se restaura al apagar la opción, al apagar la función, al silenciar esa app en ASTRA, al salir de ASTRA y, si ASTRA se cerró mal, en el siguiente arranque. Así nadie ve cada aviso dos veces y nada queda cambiado sin ASTRA.
  5. **Por app.** En Avisos se puede quitar una app de ASTRA (sigue avisando en Windows con normalidad).
- Descartado:
  - Interceptar toasts (no existe API) o inyectar en otros procesos: inseguro y frágil.
  - Apagar todos los banners de Windows de golpe (`NOC_GLOBAL_SETTING_TOASTS_ENABLED`): cambiaría una configuración global del sistema y apagaría también lo que ASTRA no muestra.
  - Mostrar las notificaciones de ASTRA como toasts de Windows: duplicaría justo lo que se quiere evitar.
- Consecuencias:
  - Coste: una lectura cada 1,5 s solo con la función encendida y el permiso dado; con la función apagada, el hilo no existe.
  - Privacidad: las notificaciones se leen en el PC, no se guardan en disco y no salen de él.
- Referencias: [Notification listener (Microsoft Learn)](https://learn.microsoft.com/en-us/windows/apps/design/shell/tiles-and-notifications/notification-listener), [ToastNotificationMode](https://learn.microsoft.com/en-us/uwp/api/windows.ui.notifications.toastnotificationmode), [WindowsAppSDK #6172](https://github.com/microsoft/WindowsAppSDK/issues/6172).
