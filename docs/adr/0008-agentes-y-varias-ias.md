# ADR 0008 — Clic solo pegado al borde, Codex y Cursor, preguntas y diffs, PRs y CI, varias IAs con respaldo

- Estado: aceptada (2026-10-05).
- Contexto: tras la auditoría se pide elegir la opción A para el conflicto con las barras de título, revisar el modo Notch, y añadir: Codex y Cursor, responder a Claude desde la gota, diffs en vivo, PRs de GitHub con CI, modelos locales (Ollama, LM Studio), otras IAs en el chat con paso automático a otra si una se queda sin saldo, y builds de Windows y Linux.

## Gota: el clic solo pegado al borde (opción A)

1. Cerrada, la gota solo toma el ratón en los 6 px de arriba (`grabDepth`, tokens de física). Más abajo, las pestañas y la barra de título de una ventana maximizada reciben el clic.
2. Sobre los botones minimizar/maximizar/cerrar de esa ventana la gota no se asoma (`over_caption_button`, ADR 0004).
3. En Notch, el notch sigue tomando el ratón entero (no hay barras de título debajo del centro superior) y no salta de pantalla mientras está abierto.

## Agentes de código

1. Un solo relé (`astra-hook`) para Claude Code, Codex y Cursor; cada sesión se identifica como `agente:id`.
2. Hooks (documentación oficial de cada uno):
   - Claude Code: `~/.claude/settings.json`, y además `PreToolUse` con `AskUserQuestion` (`--ask`, 130 s) para responder sus preguntas desde la gota.
   - Codex: `~/.codex/hooks.json`, mismo protocolo; `PermissionRequest` con `statusMessage`. Codex pide confiar en los hooks con `/hooks`.
   - Cursor: `~/.cursor/hooks.json` (versión 1). Solo eventos que no deciden nada (sesión, prompt, herramientas, ediciones, respuesta); `beforeSubmitPrompt` se contesta `{"continue": true}` al instante. Los permisos se quedan en Cursor.
3. Nada se escribe sin vista previa, huella y copia de seguridad (`.bak-<fecha>`), igual que con Claude Code (ADR de Ajustes).
4. **Preguntas**: la tarjeta muestra las opciones (una o varias, o texto propio); la respuesta vuelve como `updatedInput.answers` de `PreToolUse`. Sin respuesta en 123 s, la pregunta sigue en la terminal como si ASTRA no estuviera.
5. **Diffs en vivo**: por cada edición (`Edit`, `Write`, `MultiEdit`, `apply_patch` de Codex, `afterFileEdit` de Cursor) un diff por líneas (LCS, 2 líneas de contexto, máx. 160 líneas) y totales `+/-` por sesión. Solo se guarda en memoria.

## GitHub: PRs y CI

1. Con el token del usuario: PRs abiertas suyas y las que esperan su revisión (`/search/issues`), y el CI de las 4 más recientes (`check-runs` + `status` del último commit). Cada 90 s, nunca más.
2. Aviso solo cuando cambia algo que importa: un CI que termina (fallos primero) o una revisión nueva pedida.

## Varias IAs en el chat

1. Proveedores: Claude (API de Anthropic), OpenAI, Google Gemini (su endpoint compatible con OpenAI), OpenRouter, Ollama y LM Studio (locales, sin clave, URL editable). Los no Anthropic hablan Chat Completions con streaming SSE.
2. Claves en el almacén de secretos del sistema, una por proveedor. Ningún contexto sale sin el permiso de siempre.
3. El usuario elige la IA en Ajustes y en el propio chat. **Respaldo**: si la elegida no puede (sin saldo, límite, sobrecarga, red, sin clave, modelo inexistente, archivo no admitido) y aún no ha escrito nada, el mismo turno pasa a la siguiente del orden de Ajustes, y el chat dice cuál respondió y por qué cambió. Un error a mitad de respuesta no se reintenta (no se duplica texto).
4. Los modelos locales se listan desde el propio servidor (`/v1/models`).

## Consecuencias

- Instalar hooks de Codex o Cursor nunca ocurre solo: Ajustes muestra el JSON exacto y hace copia.
- Ninguna IA nueva comparte claves con otra; quitar una clave la saca del respaldo.
