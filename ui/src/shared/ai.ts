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

/** "Claude Opus 5.5", "OpenAI · gpt-…": how an answer's author reads. */
export function aiLabel(id: AiProviderId, model?: string, claudeNames?: { tag: string; name: string }[]): string {
  if (id === "anthropic") return claudeNames?.find((m) => m.tag === model)?.name ?? AI_NAMES.anthropic;
  return model ? `${AI_NAMES[id]} · ${model}` : AI_NAMES[id];
}
