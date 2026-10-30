import { defineConfig } from "vitest/config";
import solid from "vite-plugin-solid";
import { resolve } from "node:path";

// The UI lives in ui/; the Rust crates read ui/src/shared/tokens and locales/ too.
export default defineConfig({
  root: resolve(__dirname, "ui"),
  plugins: [solid()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, fs: { allow: [resolve(__dirname)] } },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    outDir: resolve(__dirname, "dist"),
    emptyOutDir: true,
    target: "es2022",
    sourcemap: false,
    rollupOptions: {
      input: {
        index: resolve(__dirname, "ui/index.html"),
        settings: resolve(__dirname, "ui/settings.html"),
        setup: resolve(__dirname, "ui/setup.html"),
        snip: resolve(__dirname, "ui/snip.html"),
      },
    },
  },
  resolve: { alias: { "@locales": resolve(__dirname, "locales") } },
  test: { root: resolve(__dirname), include: ["ui/src/**/*.test.ts"], environment: "node" },
});
