// The AIs the chat can use, by name (brand names are not translated).

import type { AiProviderId } from "./bridge";

export const AI_NAMES: Record<AiProviderId, string> = {
  anthropic: "Claude",
  openai: "OpenAI",
  gemini: "Gemini",
  openrouter: "OpenRouter",
  ollama: "Ollama",
  lmstudio: "LM Studio",
};

/** Runs on the user's computer (a server address, no key). */
export const isLocal = (id: AiProviderId): boolean => id === "ollama" || id === "lmstudio";

/** How long an unused chat is kept (Settings › AI); 0: until the user ends it. */
export const KEEP_CHAT_MINUTES = [5, 15, 30, 60, 240, 1440, 0];

/** "30 min", "4 h", "1 día": a keep time, in the catalog's words. */
export function keepLabel(t: (k: string, a?: Record<string, string>) => string, minutes: number): string {
  if (minutes <= 0) return t("settings.ai.keepNever");
  if (minutes % 1440 === 0) return t(minutes === 1440 ? "settings.ai.keepDay" : "settings.ai.keepDays", { n: String(minutes / 1440) });
  if (minutes % 60 === 0) return t("settings.ai.keepHours", { n: String(minutes / 60) });
  return t("settings.ai.keepMinutes", { n: String(minutes) });
}

/** A screen capture ASTRA made (crates/astra-app/src/chat.rs names them so). */
export const isCapture = (name: string): boolean => /^screenshot \d{4}-\d\d-\d\d \d\d\.\d\d\.\d\d\.png$/.test(name);

/** "Claude Opus 5.5", "OpenAI · gpt-…": how an answer's author reads. */
export function aiLabel(id: AiProviderId, model?: string, claudeNames?: { tag: string; name: string }[]): string {
  if (id === "anthropic") return claudeNames?.find((m) => m.tag === model)?.name ?? AI_NAMES.anthropic;
  return model ? `${AI_NAMES[id]} · ${model}` : AI_NAMES[id];
}
