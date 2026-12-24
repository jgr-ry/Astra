// ASTRA — the release's notes, for GitHub Actions
// (.github/workflows/release.yml) or to paste by hand.
//
//   node tools/release/notes.mjs [--out <dir>]
//
// Writes <dir>/NOTES.md: the version's news in Spanish and English, from
// locales/*.json whatsNew, and how to install it. Settings › Updates shows the
// part before the "---" (crates/astra-app/src/updates.rs notes_for).

import { readFileSync, writeFileSync, mkdirSync } from "node:fs";

const args = Object.fromEntries(
  process.argv
    .slice(2)
    .reduce((acc, a, i, all) => (a.startsWith("--") ? [...acc, [a.slice(2), all[i + 1]]] : acc), []),
);
const out = args.out ?? ".";
mkdirSync(out, { recursive: true });

const version = JSON.parse(readFileSync("package.json", "utf8")).version;
const tag = `v${version}`;
const key = `v${version.replace(/[^0-9A-Za-z]/g, "_")}`;
const news = (lang) => {
  const w = JSON.parse(readFileSync(`locales/${lang}.json`, "utf8")).whatsNew?.[key];
  if (!w) throw new Error(`locales/${lang}.json has no whatsNew.${key}`);
  return Object.keys(w)
    .sort((a, b) => Number(a) - Number(b))
    .map((k) => `- ${w[k]}`);
};
const es = news("es-ES");
const en = news("en-US");

const setupName = `ASTRA_${version}_x64-setup.exe`;
const body = `## Novedades

${es.join("\n")}

## What's new

${en.join("\n")}

---

**Windows 10 / 11:** descarga **${setupName}** y ábrelo (no pide administrador). El instalador aún no está firmado con un certificado: si Windows dice *Windows protegió tu PC*, pulsa *Más información* → *Ejecutar de todas formas*. Las copias con la 0.6.5 o posterior se actualizan solas.

**Windows 10 / 11:** download **${setupName}** and open it (no admin needed). The installer is not code-signed yet: if Windows says *Windows protected your PC*, choose *More info* → *Run anyway*. Copies on 0.6.5 or later update themselves.

**Linux (beta):** AppImage, \`.deb\` and \`.rpm\` below.
`;
writeFileSync(`${out}/NOTES.md`, body);
console.log(`NOTES.md for ${tag}`);
