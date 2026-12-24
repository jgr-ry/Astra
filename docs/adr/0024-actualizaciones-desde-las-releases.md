# ADR 0024 — Actualizaciones directas desde las releases de GitHub, sin claves

- Estado: aceptada (24 dic 2026). Sustituye la parte de actualizaciones de las ADR 0010 y 0017.
- Contexto: el sistema anterior (`tauri-plugin-updater`) exigía firmar cada versión con una clave guardada en el PC. Jose formatea a menudo y la clave se perdió: la 0.6.0 y la 0.6.4 salieron sin `latest.json` y ninguna copia se enteró.

## Decisiones

- **Qué se mira**: `api.github.com/repos/jgr-ry/Astra/releases/latest` (nunca borradores ni *pre-releases*). La versión es la etiqueta; el archivo, el `*setup*.exe` (Windows) o la `.AppImage` (Linux).
- **Qué se comprueba**: HTTPS, que el archivo sea de las releases de este repositorio, y su tamaño y SHA-256 contra lo que da la API; otra vez justo antes de ejecutarlo.
- **Qué se pierde**: la firma protegía también si alguien entraba en la cuenta de GitHub. Ahora la confianza es esa cuenta. Lo decidió Jose: una clave que se pierde deja a todos sin actualizaciones.
- **Bucles**: una release con la etiqueta de una versión y el instalador de otra se ofrecería para siempre. ASTRA apunta la versión antes de instalarla sola (`state/update-tried.json`) y no la repite; a mano, sí.
- **Cuándo**: igual que antes (45 s tras arrancar, cada 6 h, instalar con el PC en reposo).
- **Las copias 0.6.4 y anteriores** no pueden pasar solas: buscan un `latest.json` firmado con la clave perdida.
