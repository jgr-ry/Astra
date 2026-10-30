// ASTRA — walks the setup in a browser (the page in `npm run dev`) at several
// window sizes, in the dark and the light theme, the first-time setup and the
// notice alone (`?consent`): at each step, can the footer's buttons be clicked
// (nothing covers them), does anything spill under the footer outside a box
// that scrolls, and is the notice's checkbox within reach. QA 228–229: the
// notice that could not be accepted in the dark theme, the shapes that covered
// the buttons at the setup's own width.
//
//   npm run dev                                   (vite on :1420)
//   NODE_PATH=$(npm root -g) node tools/dev/setup-audit.cjs [shots-folder]
//
// Needs Playwright with Chromium (installed globally in the cloud sandbox).
// Prints one line per step and exits with 1 if any step has a problem.

const { chromium } = require("playwright");

const BASE = process.env.ASTRA_DEV_URL || "http://localhost:1420";
// The setup's own size (760 × 600 at 100 % text), what a small screen leaves
// it, its minimum, and a large one.
const SIZES = [
  [760, 600],
  [640, 480],
  [480, 400],
  [1000, 720],
];
const THEMES = ["dark", "light"];
const shots = process.argv[2];

(async () => {
  const browser = await chromium.launch();
  let problems = 0;
  for (const query of ["", "?consent"]) {
    for (const [width, height] of SIZES) {
      for (const theme of THEMES) {
        const context = await browser.newContext({ viewport: { width, height }, colorScheme: theme, locale: "es-ES" });
        const page = await context.newPage();
        await page.goto(`${BASE}/setup.html${query}`, { waitUntil: "networkidle" });
        const seen = new Set();
        for (let i = 0; i < 8; i++) {
          await page.waitForTimeout(450);
          const r = await page.evaluate(() => {
            const step = document.querySelector(".setup-main")?.dataset.step;
            const foot = document.querySelector(".setup-foot").getBoundingClientRect();
            const buttons = [...document.querySelectorAll(".setup-foot button")].map((b) => {
              const box = b.getBoundingClientRect();
              const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
              const ok = !!hit && (hit === b || b.contains(hit));
              return { text: b.textContent.trim(), ok, coveredBy: ok ? null : hit?.className || hit?.tagName || null };
            });
            const scrolls = (el) => {
              for (let a = el.parentElement; a && !a.classList.contains("setup-main"); a = a.parentElement) {
                const o = getComputedStyle(a).overflowY;
                if (o === "auto" || o === "scroll") return true;
              }
              return false;
            };
            const spill = [...document.querySelectorAll(".setup-main *")]
              .filter((e) => {
                const box = e.getBoundingClientRect();
                return box.height > 0 && box.bottom > foot.top + 1 && !scrolls(e);
              })
              .map((e) => e.className || e.tagName)
              .slice(0, 4);
            const checkbox = document.querySelector(".setup-accept input")?.getBoundingClientRect();
            return { step, buttons, spill, checkboxInReach: checkbox ? checkbox.bottom <= foot.top : null };
          });
          if (!r.step || seen.has(r.step)) break;
          seen.add(r.step);
          const bad = r.buttons.some((b) => !b.ok) || r.spill.length > 0 || r.checkboxInReach === false;
          if (bad) problems++;
          console.log(`${query || "new"} ${width}x${height} ${theme} ${r.step}: ${bad ? "PROBLEM " + JSON.stringify(r) : "ok"}`);
          if (shots) await page.screenshot({ path: `${shots}/${query ? "notice" : "new"}-${width}x${height}-${theme}-${r.step}.png` });
          if (r.step === "consent" || r.step === "done") break;
          try {
            await page.locator(".setup-foot button").last().click({ timeout: 2000 });
          } catch (e) {
            console.log(`   cannot press the last button: ${e.message.split("\n")[0]}`);
            problems++;
            break;
          }
        }
        await context.close();
      }
    }
  }
  await browser.close();
  console.log(problems ? `${problems} problem(s)` : "no problems");
  process.exit(problems ? 1 : 0);
})();
