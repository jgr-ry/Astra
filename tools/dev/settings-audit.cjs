// ASTRA — walks every Settings page in a browser (the page in `npm run dev`)
// at the window's default size, its minimum and a smaller one, in the dark
// and the light theme, with and without Mica, and as Linux on Wayland and a
// desktop PC (`?wayland`, `?desktop`). On each page it looks for:
//
//   - a page wider than the window (a scroll bar sideways, a control past the edge);
//   - a row whose words are squeezed by its controls (a letter per line);
//   - a control another element covers (it cannot be clicked);
//   - text cut off without an ellipsis;
//   - a select that shows a choice other than the one set;
//   - a key or placeholder shown instead of words ("settings.x.y", "{name}");
//   - text below WCAG AA contrast (4.5:1, 3:1 for large text).
//
// Contrast is measured over the theme's own opaque page, or over an
// approximation of Mica (#202024 dark, #f3f3f3 light) where the page lets it
// through: the real material varies with the wallpaper.
//
//   npm run dev                                       (vite on :1420)
//   NODE_PATH=$(npm root -g) node tools/dev/settings-audit.cjs [shots-folder]
//
// ASTRA_PAGES=drop,ai limits the pages. Needs Playwright with Chromium.
// Prints one line per page and variant; exits with 1 if anything is found.

const { chromium } = require("playwright");

const BASE = process.env.ASTRA_DEV_URL || "http://localhost:1420";
const ALL = ["general", "features", "drop", "panel", "files", "today", "notifications", "sounds", "ai", "claude", "integrations", "phone", "dictation", "automations", "shortcuts", "appearance", "accessibility", "system", "privacy", "backups", "updates", "developer", "about"];
const PAGES = process.env.ASTRA_PAGES ? process.env.ASTRA_PAGES.split(",") : ALL;
// Settings' default size, its minimum (tauri.conf.json) and a smaller screen.
const SIZES = [
  [920, 640],
  [760, 520],
  [640, 440],
];
const VARIANTS = [
  { name: "dark", theme: "dark", query: "" },
  { name: "light", theme: "light", query: "" },
  { name: "dark-opaque", theme: "dark", query: "", mica: false },
  { name: "light-opaque", theme: "light", query: "", mica: false },
  { name: "wayland-light", theme: "light", query: "&wayland" },
  { name: "desktop-dark", theme: "dark", query: "&desktop&updates" },
];
const shots = process.argv[2];

function inspect() {
  const out = [];
  const content = document.querySelector(".content");
  const cr = content.getBoundingClientRect();
  if (content.scrollWidth > content.clientWidth + 1) out.push(`page scrolls sideways (${content.scrollWidth} > ${content.clientWidth})`);
  const scrolls = (el) => {
    for (let a = el.parentElement; a && a !== content; a = a.parentElement) {
      const o = getComputedStyle(a).overflowX;
      if (o === "auto" || o === "scroll" || o === "hidden") return true;
    }
    return false;
  };
  for (const e of content.querySelectorAll("*")) {
    const b = e.getBoundingClientRect();
    if (b.width === 0 || scrolls(e)) continue;
    if (b.right > cr.right + 1 || b.left < cr.left - 1) out.push(`past the edge: ${e.tagName.toLowerCase()}.${e.className}`);
  }
  for (const row of content.querySelectorAll(".row")) {
    const text = row.querySelector(":scope > .row-text");
    if (text && text.textContent.trim() && text.getBoundingClientRect().width < 90)
      out.push(`words squeezed to ${Math.round(text.getBoundingClientRect().width)} px: "${text.textContent.trim().slice(0, 30)}"`);
    // Taller than what it holds: a gap between the words and the control.
    if (text) {
      const inner = [...text.children].reduce((h, c) => h + c.getBoundingClientRect().height, 0);
      if (text.getBoundingClientRect().height > inner + 12) out.push(`empty space in a row: "${text.textContent.trim().slice(0, 30)}"`);
    }
  }
  for (const e of document.querySelectorAll(".settings *")) {
    const cs = getComputedStyle(e);
    if (e.children.length > 0 || !e.textContent.trim() || ["SELECT", "INPUT", "PRE"].includes(e.tagName)) continue;
    if (e.scrollWidth > e.clientWidth + 1 && cs.overflowX === "hidden" && cs.textOverflow !== "ellipsis")
      out.push(`text cut off: ${e.tagName.toLowerCase()}.${e.className} "${e.textContent.trim().slice(0, 30)}"`);
  }
  for (const el of content.querySelectorAll("button, input, select, textarea, a[href], [tabindex='0']")) {
    if (el.getBoundingClientRect().width === 0) continue;
    el.scrollIntoView({ block: "center" });
    const b = el.getBoundingClientRect();
    const hit = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2);
    if (!hit || !(hit === el || el.contains(hit)))
      out.push(`covered: ${el.tagName.toLowerCase()}.${el.className} "${(el.getAttribute("aria-label") || el.textContent).trim().slice(0, 25)}" by ${hit ? hit.tagName.toLowerCase() + "." + hit.className : "nothing"}`);
  }
  content.scrollTop = 0;
  for (const s of content.querySelectorAll("select")) {
    const chosen = [...s.options].find((o) => o.hasAttribute("selected"));
    if (s.selectedIndex < 0) out.push(`select shows nothing: ${s.getAttribute("aria-label")}`);
    else if (chosen && s.value !== chosen.value) out.push(`select shows "${s.value}", set to "${chosen.value}": ${s.getAttribute("aria-label")}`);
  }
  const text = document.body.innerText;
  // A catalogue key ("settings.ai.title"), not a file name ("settings.json").
  const key = (text.match(/\b(settings|setup|linux|panel|connect)\.[a-zA-Z]+(\.[a-zA-Z0-9]+)*/g) ?? []).find((k) => !/\.(json|js|md|log)$/.test(k));
  if (key) out.push(`key instead of words: ${key}`);
  const hole = text.match(/.{0,20}(\{[a-zA-Z]+\}|undefined|NaN|\[object Object\]).{0,20}/);
  if (hole) out.push(`hole in a text: "${hole[0]}"`);

  // Contrast.
  const parse = (c) => {
    const m = c.match(/rgba?\(([^)]+)\)/);
    if (!m) return null;
    const v = m[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    return [v[0], v[1], v[2], v[3] ?? 1];
  };
  const over = (top, bottom) => [0, 1, 2].map((i) => top[i] * top[3] + bottom[i] * (1 - top[3])).concat(1);
  const lum = (c) => {
    const f = (x) => ((x /= 255) <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
    return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
  };
  const dark = document.documentElement.dataset.theme === "dark";
  const page = parse(getComputedStyle(document.body).backgroundColor);
  const base = page && page[3] >= 1 ? page : dark ? [32, 32, 36, 1] : [243, 243, 243, 1];
  const behind = (e) => {
    const layers = [];
    for (let a = e; a; a = a.parentElement) {
      const c = parse(getComputedStyle(a).backgroundColor);
      if (c && c[3] > 0) layers.push(c);
      if (c && c[3] >= 1) break;
    }
    let bg = base;
    for (let i = layers.length - 1; i >= 0; i--) bg = over(layers[i], bg);
    return bg;
  };
  const seen = new Set();
  for (const e of document.querySelectorAll(".settings *")) {
    if (![...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) continue;
    if (e.closest("[data-disabled], :disabled, [aria-hidden='true']")) continue;
    const cs = getComputedStyle(e);
    if (cs.visibility === "hidden") continue;
    let opacity = 1;
    for (let a = e; a; a = a.parentElement) opacity *= parseFloat(getComputedStyle(a).opacity);
    const bg = behind(e);
    const c = parse(cs.color);
    const fg = over([c[0], c[1], c[2], c[3] * opacity], bg);
    const [hi, lo] = [lum(fg), lum(bg)].sort((a, b) => b - a);
    const ratio = (hi + 0.05) / (lo + 0.05);
    const size = parseFloat(cs.fontSize);
    const large = size >= 18.66 || (size >= 14 && Number(cs.fontWeight) >= 700);
    const what = `${e.tagName.toLowerCase()}.${e.className}`;
    if (ratio < (large ? 3 : 4.5) && !seen.has(what)) {
      seen.add(what);
      out.push(`contrast ${ratio.toFixed(2)}:1: ${what} "${e.textContent.trim().slice(0, 30)}"`);
    }
  }
  return out;
}

(async () => {
  const browser = await chromium.launch();
  let problems = 0;
  for (const [width, height] of SIZES) {
    for (const v of VARIANTS) {
      const context = await browser.newContext({ viewport: { width, height }, colorScheme: v.theme, locale: "es-ES" });
      const page = await context.newPage();
      const errors = new Set();
      page.on("pageerror", (e) => errors.add(e.message));
      for (const id of PAGES) {
        await page.goto(`${BASE}/settings.html?page=${id}${v.query}`, { waitUntil: "networkidle" });
        await page.waitForSelector(".content .page");
        if (v.mica === false) await page.evaluate(() => (document.documentElement.dataset.mica = "false"));
        // The page fades and slides in; measure it settled.
        await page.waitForTimeout(500);
        const found = await page.evaluate(inspect);
        problems += found.length;
        console.log(`${id} ${width}x${height} ${v.name}: ${found.length ? "\n   " + found.join("\n   ") : "ok"}`);
        if (shots) await page.screenshot({ path: `${shots}/settings-${id}-${width}x${height}-${v.name}.png` });
      }
      for (const e of errors) {
        console.log(`   error on the page: ${e}`);
        problems++;
      }
      await context.close();
    }
  }
  await browser.close();
  console.log(problems ? `${problems} problem(s)` : "no problems");
  process.exit(problems ? 1 : 0);
})();
