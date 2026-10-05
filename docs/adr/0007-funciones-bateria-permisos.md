# ADR 0007 — Funciones que se apagan del todo, ahorro de batería solo en portátiles y permisos por ventana

- Estado: aceptada (2026-10-05).
- Contexto: la auditoría pide poder encender y apagar funciones desde Ajustes sin afectar a la estabilidad, que el "Modo ahorro de batería" exista solo en portátiles y que ninguna parte de ASTRA pueda más de lo que necesita.

## Funciones

1. `features.json` (dominio de configuración con versión y migración): música, Claude Code, chat, integraciones, notificaciones de Windows, portapapeles, paleta, sistema y automatizaciones. La migración hereda los dos interruptores que existían antes (`showMedia`, `clipboardHistory`).
2. **Apagada = apagada del todo**: el servicio se para (`features::apply`): sin sondeo, sin red, sin escuchar eventos de Windows, sin atajo global. Sus ajustes se conservan.
3. La gota deja de ofrecer sus vistas y acciones al momento (sin recargar). En Ajustes, la página de una función apagada lo dice arriba con un botón "Encender".

## Ahorro de batería

1. **Qué es un portátil**: `PowerDeterminePlatformRoleEx` dice móvil/pizarra, o hay una batería de sistema que no es un SAI (`GetPwrCapabilities`: `SystemBatteriesPresent` y no `BatteriesAreShortTerm`). Se calcula una vez.
2. En un PC de escritorio la opción **no aparece** (ni en Sistema ni las reglas y plantillas de batería en Automatizaciones, salvo una ya creada) y ASTRA nunca ahorra.
3. En un portátil: Automático (ahorro de energía de Windows, o con batería al 20 % o menos), Con batería, o Nunca. Ahorrando: movimiento sin rebote (preset mínimo), integraciones consultadas 4 veces menos, vista Sistema cada 3 s, sensor de pantalla completa cada 5 s. Todo sigue funcionando.
4. Se entera por `RegisterPowerSettingNotification` (enchufe, porcentaje, ahorro de energía), sin sondeo.

## Permisos por ventana

1. Cada comando de ASTRA tiene su permiso (`build.rs`, `AppManifest`) y cada ventana una *capability*: la gota no puede guardar claves, restaurar copias, cambiar el inicio con Windows, editar automatizaciones ni tocar los hooks de Claude Code; eso solo lo puede Ajustes.
2. Un test (`ui/src/shared/commands.test.ts`) lee `lib.rs`, `build.rs`, las *capabilities* y el código de la UI: cada comando registrado tiene permiso, cada ventana tiene justo los que usa y ninguno más.

## Consecuencias

- Añadir un comando exige añadirlo a `build.rs` y a la *capability* de la ventana que lo usa (el test falla si no).
- Un ajuste guardado por una versión más nueva de ASTRA se lee pero no se sobrescribe (`readOnly`); Ajustes lo explica.
