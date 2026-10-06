# ADR 0013 — Un chat que dice por qué falla, GitHub como Coucou y sonidos propios

- Estado: aceptada (6 oct 2026).
- Contexto: Jose ve que todas las IAs del chat dicen "sin saldo" (tiene Claude Max y los planes gratis de OpenAI y Gemini), que la conexión con GitHub no le enseña sus repos, y pide revisar Coucou (chat, GitHub, sonidos) y traer lo que sirva.
- Decisiones de Jose: Claude por la API con créditos más opciones gratis (no usar la suscripción Max desde ASTRA); traer el GitHub de Coucou; sonidos nuevos propios.

## Lo que pasaba (registro del PC de Jose)

| IA | Respuesta | Qué era |
|---|---|---|
| Claude | 400 "Your credit balance is too low to access the Anthropic API" | Real: el plan Pro/Max vale para claude.ai y Claude Code, no para la API, que se paga aparte por uso. |
| OpenAI | 429 "You have no credits remaining" | Real: ChatGPT (gratis o de pago) no incluye la API. |
| Gemini | 404 "models/gemini-2.5-flash is no longer available to new users. Please update your code to use models/…" | Error nuestro: un modelo retirado para cuentas nuevas. La API de Gemini sí tiene plan gratis. |

El chat solo enseñaba el último motivo ("sin saldo"), así que parecía que las tres estaban sin saldo.

Anthropic solo permite usar la suscripción (Pro/Max) en Claude Code y claude.ai; ASTRA no la usa.

## Chat

- **Modelo que falta o está retirado**: si una IA (no Claude) contesta "modelo" o no tiene modelo, ASTRA pide su lista (`/models`) y elige uno: el que el propio error sugiere ("use models/…"), si no el Flash estable más nuevo de Gemini (o `gemini-flash-latest`), el "mini" más nuevo de OpenAI, un modelo gratis de OpenRouter, o el primero local; nunca el que acaba de fallar. Lo guarda en Ajustes y repite la pregunta una vez (`pick_model`, `suggested_model`).
- **Cuotas**: el `insufficient_quota` de OpenAI y "no credits/credit balance" son "sin créditos"; el `RESOURCE_EXHAUSTED` de Gemini es el límite del plan gratis (esperar), y un límite de 0 es un modelo que no es gratis (elegir otro). Antes cualquier "quota" era "sin saldo".
- **Por qué no respondió cada IA**: el chat lista cada IA que falló con su motivo en sus palabras ("Claude: sin créditos de API. El plan Pro o Max sirve en claude.ai y en Claude Code, pero la API se paga aparte") y el arreglo a mano: "Añadir créditos" (página de facturación de Claude, OpenAI u OpenRouter, tabla fija en Rust) o "Ajustes de IA".
- Ajustes › IA lo explica junto a cada IA; los modelos gratis de OpenRouter (`:free`) salen primero y marcados.

## GitHub como Coucou

- Adaptado del `GitHubPulse`/`GitHubActivity` de Coucou (MIT): **una consulta GraphQL** cada 90 s (tus pull requests abiertas con su CI y su revisión, las que te piden revisar, la CI de la rama principal de tus 10 repositorios con push más reciente) y el **calendario de contribuciones** cada 30 min. Antes eran hasta 16 llamadas REST por vuelta.
- **Avisos**: CI roja en una PR tuya, rama principal en rojo, nueva petición de revisión, CI de una PR en verde; un commit nuevo cuya CI ya terminó entre dos vueltas también avisa. Lo que GitHub no pudo contestar una vez (sección `null`) conserva lo anterior: nunca es noticia.
- **La gota**: la ficha resume (revisiones, CI roja, rama principal, PRs abiertas o contribuciones del año) y al pulsarla se abre una página de GitHub con la cuadrícula de contribuciones y las tres listas; cada fila abre su página.
- Un sondeo que falla queda en el registro una vez por motivo (antes solo en modo detallado).

## Sonidos propios

- Los de Coucou están reservados por su autor (`LICENSE-ASSETS.md`) y, si vienen de Apple, son de Apple: no se usan.
- Nuevos, sintetizados con Web Audio: cada nota son parciales sinusoidales con las proporciones de un cristal, una barra de madera o una campanita, cada uno con su caída, más un golpe de ruido filtrado de 12 ms. Te necesita (dos notas de madera que suben), terminado (arpegio de cristal), notificación, nota (un "pop"), bien (campanitas) y error (dos golpes graves). Ajustes › Avisos y silencio permite escuchar cada uno.

## Otros

- Vista previa en el navegador y Wayland (la página hace de puntero): la pulsación cuenta al bajar el botón, como en Rust; un botón que se reemplaza a sí mismo (la ficha de GitHub abriendo su página) ya no cierra el panel.
