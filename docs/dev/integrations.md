# Integraciones en vivo: conectar con una clave (y, opcional, apps OAuth)

> GitHub Actions, Vercel, Stripe y Cal.com en la isla, sin servidor propio de ASTRA.
> Código: `crates/astra-core/src/live/` (lógica pura y pruebas con JSON grabados; `keys.rs` para «Conectar», `oauth.rs` para el inicio de sesión), `crates/astra-app/src/live.rs` (peticiones, conexión, sondeo), `ui/src/settings/live.tsx` (Ajustes) y `ui/src/state/live.ts` (isla).

## Lo normal: «Conectar» con una clave

ASTRA no trae apps OAuth registradas (los ID de cliente de serie están vacíos), así que el camino principal es una clave o token que el usuario crea en la propia plataforma. En Ajustes › Integraciones › (plataforma):

1. **Conectar** abre en el navegador la página donde se crea la clave (rellenada cuando la plataforma lo permite) y enseña 2–3 pasos y un campo para pegarla. En Windows, si al volver hay una clave de esa plataforma copiada, ofrece «Usar esta» (Rust lee el portapapeles; la página solo ve `ghp_…a1b2`).
2. **Guardar** comprueba la clave **antes** de guardarla: forma (`keys::check_shape`: una `pk_` de Stripe, una clave de otro servicio, espacios…), y luego las peticiones de `keys::probes` contra la plataforma. Si todo responde, la clave va **solo** al Administrador de credenciales (Windows; llavero en Linux) por el mismo camino que cualquier clave (`commands::integration_key_set`), se guarda quién es («Conectado como jgr-ry») y se enciende el interruptor de la isla.
3. **Desconectar** borra la clave (y, si la hubo, la sesión y su renovación) y apaga el interruptor.

| | Página que abre | Qué hay que marcar | Cómo se comprueba | Cabeceras |
|---|---|---|---|---|
| GitHub | `https://github.com/settings/tokens/new?description=ASTRA&scopes=repo` (token clásico, rellenado: solo elegir caducidad y «Generate token») | Nada: `repo` ya viene marcado (los tokens clásicos no tienen permiso de solo lectura para Actions de repos privados) | `GET /user` (quién) y la cabecera `X-OAuth-Scopes` debe incluir `repo` | `Authorization: Bearer`, `X-GitHub-Api-Version: 2022-11-28` |
| GitHub, solo lectura | `https://github.com/settings/personal-access-tokens/new?…&actions=read&contents=read&pull_requests=read&checks=read&statuses=read` (plantilla *fine-grained*, `connect::GITHUB_TOKEN_TEMPLATE`) | Elegir los repositorios en «Repository access» | `GET /user` (sin cabecera de *scopes*: sus permisos se ven al usarlo) | igual |
| Vercel | `https://vercel.com/account/settings/tokens` (no admite relleno) | Nombre y, en «Scope», el equipo de los proyectos | `GET /v6/deployments?limit=1` (un token de equipo o proyecto no puede leer `/v2/user`; el nombre se intenta después) | `Authorization: Bearer` |
| Stripe | `https://dashboard.stripe.com/apikeys` (Stripe no documenta relleno de claves restringidas) | «Create restricted key», «Read» en Balance, Charges, Disputes, Events, Invoices y Subscriptions | `GET /v1/balance` (la ficha) y `GET /v1/events?limit=1` (la isla); el nombre, con `GET /v1/account` si la clave puede | `Authorization: Basic` con la clave como usuario (equivale a `Bearer`) |
| Cal.com | `https://app.cal.com/settings/developer/api-keys` | «New», nombre y caducidad | `GET /v2/me` (quién) y `GET /v2/bookings?take=1` | `Authorization: Bearer cal_…`, `cal-api-version: 2024-08-13` |

Respuestas: 401 → «La clave no vale»; 403 → «Le falta permiso para leer …» (Vercel responde 403 con `invalidToken: true` a un token malo: eso también es «no vale»); 429 → «pide calma»; sin red → «No hay conexión». Ningún log lleva la clave: solo la plataforma y el motivo.

Por qué Disputes, Invoices y Subscriptions en Stripe: la isla lee `/v1/events` de cobros, disputas, suscripciones y facturas fallidas; Stripe no aclara si una clave restringida ve eventos de objetos que no puede leer, así que se piden en lectura (nada de escritura).

## Opcional: iniciar sesión con OAuth (para quien registre sus apps)

Todo lo de abajo sigue en el código, pero en Ajustes solo aparece **Iniciar sesión** cuando hay un ID de cliente (de serie o pegado en **Avanzado**, plegado y visible solo sin conexión). Sin ID de cliente no se enseña ningún botón que no pueda funcionar.

### Cómo funciona

| | GitHub | Vercel | Stripe | Cal.com |
|---|---|---|---|---|
| Inicio de sesión | *Device flow*: código en Ajustes, se escribe en github.com/login/device | Navegador + PKCE, vuelta a `http://127.0.0.1:47821/callback` | Navegador (instalar la app de Stripe), vuelta a la misma dirección | Navegador + PKCE, vuelta a la misma dirección |
| Secreto en el PC | Ninguno | Ninguno (cliente público) | **La clave de la cuenta que publica la app** | Ninguno (cliente público) |
| ¿Funciona sin registrar nada? | No | No | No | No |
| Alternativa que funciona hoy | «Conectar» (token) | «Conectar» (token) | «Conectar» (clave `rk_…`) | «Conectar» (clave de API) |

- Los tokens (y el *refresh token*) van **solo** al Administrador de credenciales de Windows (en Linux, al llavero del sistema), con los mismos nombres que una clave pegada a mano. «Desconectar» los borra. Ningún log contiene un token (`Tokens` no los imprime ni con `{}`).
- El puerto de vuelta es **fijo (47821), no aleatorio**: Cal.com y Stripe comparan la `redirect_uri` registrada carácter a carácter (puerto incluido) y Vercel tampoco promete aceptar otro puerto. Un puerto aleatorio haría imposible registrar la app. El servidor de vuelta escucha solo en `127.0.0.1`, solo durante el inicio de sesión (5 minutos como mucho), comprueba `state`, atiende una única petición buena y se cierra.
- El ID de cliente de cada plataforma está en **un solo sitio**: las constantes `GITHUB_CLIENT_ID`, `VERCEL_CLIENT_ID`, `STRIPE_CLIENT_ID` y `CALCOM_CLIENT_ID` de `crates/astra-core/src/live/oauth.rs`. Hoy están vacías. Mientras lo estén, se puede pegar uno en Ajustes › Integraciones › (plataforma) › **Avanzado**, y ese gana sobre el de serie; entonces aparece «Iniciar sesión con …» junto a «Conectar».
- Cada plataforma tiene su propio interruptor en Ajustes y solo se consulta mientras: la función Integraciones está encendida, hay clave (o sesión) y su interruptor está encendido. Con ETag (GitHub, Vercel), espera creciente tras errores, respeto a `Retry-After` y a los límites de GitHub, cuatro veces más despacio ahorrando batería y nada con el PC en reposo.

### GitHub (OAuth App con *device flow*)

1. Entra en <https://github.com/settings/developers> › **OAuth Apps** › **New OAuth App** (para una organización: *Settings › Developer settings › OAuth Apps* de la organización).
2. Rellena:
   - **Application name**: `ASTRA`.
   - **Homepage URL**: la web del proyecto (cualquier URL válida).
   - **Authorization callback URL**: `http://127.0.0.1:47821/callback` (el *device flow* no la usa, pero GitHub pide una).
3. **Register application**.
4. En la página de la app, marca **Enable Device Flow** y guarda (**Update application**). Sin esto, el inicio de sesión falla con «La app OAuth de GitHub no tiene activado el Device Flow».
5. Copia el **Client ID** (`Ov23li…`). **No** generes ni copies ningún *client secret*: el *device flow* no lo usa y no debe ir dentro de la app.
6. Pon el Client ID en `GITHUB_CLIENT_ID` (o pégalo en Ajustes › GitHub Actions › Avanzado para probar).

Permiso que pide ASTRA: `repo`, porque las OAuth Apps no tienen un permiso de solo lectura para Actions de repositorios privados (con solo repositorios públicos bastaría sin ninguno). Si eso es demasiado, la alternativa es una **GitHub App** (también con *device flow*: «Enable Device Flow» en sus ajustes) con permisos de solo lectura **Actions** y **Metadata**; GitHub ignora entonces los *scopes*. En ese caso:
- Instálala en los repositorios que quieras seguir (la lista de Ajustes solo enseña esos).
- Desmarca **Expire user authorization tokens**: GitHub pide el *client secret* para renovar los tokens de una GitHub App, y ASTRA no lo guarda.

Sin app: «Conectar» (arriba).

### Vercel («Sign in with Vercel»)

1. En el equipo de Vercel: **Settings › Apps › Create**. Nombre (único en Vercel), *slug* y logo opcional. **Save**.
2. En **Manage** de la app:
   - **Authorization Callback URLs**: añade `http://127.0.0.1:47821/callback`.
   - **Client authentication**: activa **Public, non-confidential clients** (sin secreto; ASTRA usa PKCE).
   - **Permissions**: activa los *scopes* `openid` y `offline_access` (este último da el *refresh token*). En permisos de proyecto, **Deployments: Read Only**.
3. Copia el **Client ID** (`cl_…`) a `VERCEL_CLIENT_ID` (o a Avanzado).

Aviso honesto: según la documentación de Vercel, los permisos para llamar a la API con el token de «Sign in with Vercel» (*Deployments*, etc.) están **en beta privada**. Sin ese acceso, el inicio de sesión funciona pero la lista de despliegues devuelve un error de permisos. Mientras tanto, «Conectar» con un token de cuenta (arriba).

El token dura una hora; ASTRA lo renueva solo con el *refresh token* un minuto antes de que caduque.

### Stripe (Stripe App con OAuth)

Aquí no hay forma de iniciar sesión «de verdad» sin servidor, y conviene decirlo claro:
- El canje del código y cada renovación (el token dura **1 hora**) se firman con **la clave secreta de la cuenta que publica la app** (`sk_…`, o una restringida con **Connect OAuth: Write**). Esa clave no puede ir dentro de ASTRA para todo el mundo.
- En modo real, Stripe exige que la `redirect_uri` sea **HTTPS**: la vuelta a `http://127.0.0.1` solo vale en modo de prueba.
- Para que otras cuentas la instalen, la app tiene que ser pública y pasar la **revisión** de Stripe.

Pasos (para tu propia cuenta, en modo de prueba):
1. Instala la Stripe CLI y crea la app: `stripe apps create astra`.
2. En `stripe-app.json`: `"stripe_api_access_type": "oauth"`, `"distribution_type": "public"`, `"allowed_redirect_uris": ["http://127.0.0.1:47821/callback"]` y los permisos `event_read`, `charge_read`, `customer_read`, `subscription_read`, `invoice_read`.
3. `stripe apps upload`. En la página de la app › **External test** › **Get started**, copia el enlace de **Test OAuth**: su `client_id` (`ca_…`) va a `STRIPE_CLIENT_ID` o a Avanzado.
4. En Avanzado › «Clave secreta de tu app de Stripe» pega la clave de **tu** cuenta de desarrollador (mejor una restringida con **Connect OAuth: Write**). Se guarda en el Administrador de credenciales y va en la cabecera `Authorization`, nunca en el formulario.

Lo recomendado: «Conectar» con una clave restringida `rk_…` (arriba). Funciona en modo real o de prueba (Ajustes lo indica: «Conectado · modo de prueba»).

Qué enseña la isla: `GET /v1/events` con `ending_before` = el último evento visto (lo anterior a encender el interruptor nunca es novedad): cobros (`+29,00 € · Juan Pérez`), cobros y facturas fallidos (rojo), suscripciones nuevas y bajas, reembolsos y disputas.

### Cal.com (cliente OAuth)

1. Entra en <https://app.cal.com/settings/developer/oauth> y crea un cliente OAuth.
2. Rellena:
   - **Redirect URI**: `http://127.0.0.1:47821/callback` (se compara exacta; caben hasta 10).
   - **Scopes**: `BOOKING_READ` y `PROFILE_READ` (como mínimo uno; ASTRA pide justo esos dos).
   - Elige cliente **público** (PKCE, sin secreto) si el formulario lo ofrece. Si solo da cliente confidencial, pega el secreto en Avanzado › «Secreto de cliente»; ASTRA lo manda como `client_secret` en el canje y en la renovación.
3. El cliente queda **pendiente**: un administrador de Cal.com lo revisa y avisa por correo. Hasta entonces no sirve para iniciar sesión.
4. Copia el **Client ID** a `CALCOM_CLIENT_ID` (o a Avanzado).

El token dura 30 minutos; se renueva solo.

Sin cliente: «Conectar» con una clave de API (arriba).

## Comprobar a mano

1. Ajustes › Funciones › Integraciones encendida.
2. Ajustes › Integraciones › (plataforma) › **Conectar**: se abre la página de la clave; créala siguiendo los pasos, pégala y **Guardar**. Debe decir «Conectado como …» con el punto verde y encender el interruptor. Prueba también una clave mala (→ «La clave no vale»), una `pk_` en Stripe y un token clásico sin `repo` (→ «Al token le falta el permiso «repo»»).
3. GitHub: marca los repositorios (y, si quieres, solo algunos workflows).
4. Lanza un workflow, un despliegue, un pago de prueba (`stripe trigger charge.succeeded`) o una reserva: la isla enseña el giro mientras dura y el resultado (✓ / ✗) o la novedad unos segundos. Un clic abre la ejecución, el despliegue, el pago o la reserva (solo páginas de esas cuatro plataformas).
5. **Desconectar** borra la clave (y la sesión y su renovación, si las hay) del Administrador de credenciales y apaga el interruptor.
6. Con un ID de cliente en Avanzado: **Iniciar sesión con …** (GitHub enseña el código grande: «Copiar y abrir github.com/login/device»; los demás abren el navegador y la pestaña dice que ya puedes volver a ASTRA).

Vista previa en el navegador (sin ASTRA): `http://localhost:<puerto>/?island&ci`, `?ci=success|failure`, `?deploy`, `?deploy=ready|error`, `?stripe`, `?stripe=failed|refund|dispute|subscribed|unsubscribed`, `?cal`, `?cal=cancelled|rescheduled`; Ajustes: `/settings.html?page=integrations` enseña GitHub conectado, `&connect=vercel` los pasos de «Conectar» de Vercel abiertos y `?signin=github` el código de GitHub esperando.
