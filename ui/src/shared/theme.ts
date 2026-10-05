// Design tokens → CSS custom properties. Components only use var(--astra-*),
// never literal colours, so a theme is just another set of values.

export type ThemeName = "dark" | "light";
export type ThemePref = ThemeName | "system";

const common = {
  "--astra-font": `"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`,
  "--astra-font-display": `"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif`,
};

const themes: Record<ThemeName, Record<string, string>> = {
  dark: {
    "--astra-glass-top": "rgba(44, 46, 56, 0.96)",
    "--astra-glass-bottom": "rgba(18, 19, 25, 0.97)",
    "--astra-edge": "rgba(255, 255, 255, 0.09)",
    "--astra-highlight": "rgba(255, 255, 255, 0.12)",
    "--astra-shadow": "rgba(0, 0, 0, 0.42)",
    "--astra-core": "rgba(236, 240, 255, 0.95)",
    "--astra-core-glow": "rgba(150, 170, 255, 0.35)",
    "--astra-text": "rgba(245, 246, 250, 0.96)",
    "--astra-text-2": "rgba(235, 237, 245, 0.56)",
  },
  light: {
    "--astra-glass-top": "rgba(252, 252, 254, 0.97)",
    "--astra-glass-bottom": "rgba(236, 238, 243, 0.97)",
    "--astra-edge": "rgba(0, 0, 0, 0.08)",
    "--astra-highlight": "rgba(255, 255, 255, 0.9)",
    "--astra-shadow": "rgba(20, 24, 40, 0.22)",
    "--astra-core": "rgba(28, 32, 44, 0.9)",
    "--astra-core-glow": "rgba(90, 110, 220, 0.25)",
    "--astra-text": "rgba(18, 20, 26, 0.94)",
    "--astra-text-2": "rgba(18, 20, 26, 0.55)",
  },
};

export function applyTheme(pref: ThemePref): void {
  const name: ThemeName = pref === "system" ? (window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark") : pref;
  const root = document.documentElement;
  for (const [k, v] of Object.entries({ ...common, ...themes[name] })) root.style.setProperty(k, v);
  root.dataset.theme = name;
}
