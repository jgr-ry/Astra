// ASTRA — the release's notes (and, when the installer is signed, the
// latest.json every installed ASTRA reads), for GitHub Actions
// (.github/workflows/release.yml). The same content tools/release/publish.ps1
// makes on JoseGR's PC.
//
//   node tools/release/notes.mjs --repo jgr-ry/Astra --out <dir> [--setup <ASTRA_x_x64-setup.exe>]
//
// Writes <dir>/NOTES.md (the version's news in Spanish and English, from
// locales/*.json whatsNew) and, with --setup whose .sig exists next to it,
// <dir>/latest.json pointing at this release's own download.

import { readFileSync, writeFileSync, existsSync, mkdirSync } from "node:fs";
import { basename } from "node:path";

const args = Object.fromEntries(
  process.argv
    .slice(2)
    .reduce((acc, a, i, all) => (a.startsWith("--") ? [...acc, [a.slice(2), all[i + 1]]] : acc), []),
);
const repo = args.repo ?? "jgr-ry/Astra";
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

const setupName = args.setup ? basename(args.setup) : `ASTRA_${version}_x64-setup.exe`;
// Installed copies are only offered a signed build (latest.json): the notes
// must not promise it otherwise.
const signed = Boolean(args.setup) && existsSync(`${args.setup}.sig`);
const updates = signed
  ? {
      es: "Las copias ya instaladas se actualizan solas.",
      en: "Installed copies update themselves.",
      end: "\nEvery update is signed: ASTRA only installs packages carrying JoseGR's update signature.\n",
    }
  : {
      es: "Si ya tienes ASTRA, instálalo encima: esta versión no se ofrece sola y tus ajustes se conservan.",
      en: "If you already have ASTRA, install it on top: this version is not offered automatically and your settings are kept.",
      end: "",
    };
const body = `## Novedades

${es.join("\n")}

## What's new

${en.join("\n")}

---

**Windows 10 / 11:** descarga **${setupName}** y ábrelo (no pide administrador). El instalador aún no está firmado con un certificado: si Windows dice *Windows protegió tu PC*, pulsa *Más información* → *Ejecutar de todas formas*. ${updates.es}

**Windows 10 / 11:** download **${setupName}** and open it (no admin needed). The installer is not code-signed yet: if Windows says *Windows protected your PC*, choose *More info* → *Run anyway*. ${updates.en}

**Linux (beta):** AppImage, \`.deb\` and \`.rpm\` below.
${updates.end}`;
writeFileSync(`${out}/NOTES.md`, body);
console.log(`NOTES.md for ${tag}`);

if (signed) {
  const entry = {
    url: `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(setupName)}`,
    signature: readFileSync(`${args.setup}.sig`, "utf8").trim(),
  };
  const latest = {
    version,
    notes: `Novedades de ASTRA ${version}\n\n${es.join("\n")}`,
    pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    platforms: { "windows-x86_64-nsis": entry, "windows-x86_64": entry },
  };
  writeFileSync(`${out}/latest.json`, JSON.stringify(latest, null, 2));
  console.log("latest.json (signed installer)");
} else {
  console.log("no signature: no latest.json (installed copies are not offered this build)");
}
