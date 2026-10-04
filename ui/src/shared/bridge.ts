// Typed bridge to the Rust side. In a plain browser (`npm run dev`) every call is
// a no-op, so the bodies can be iterated on without building the app.
//
// Types mirror crates/astra-app/src/{commands,surface}.rs. They are written by
// hand for M1; generating them from Rust (ts-rs) is tracked in docs/dev/M1.md.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Where the surface window sits: hanging from the top edge, centred on the drop. */
export interface Placement {
  /** The monitor's bounds in window-logical pixels (anything outside is clipped). */
  bounds: Rect;
  scale: number;
  windowWidth: number;
  windowHeight: number;
  /** The window is being dragged or is gliding. */
  moving: boolean;
}

export interface ResolvedLanguage {
  tag: string;
  source: "manual" | "system" | "fallback";
  detected: string | null;
}

export interface BootInfo {
  version: string;
  language: ResolvedLanguage;
  theme: "dark" | "light";
  reducedMotion: boolean;
  /** Developer Mode: outline the window and show the body's state. */
  outline: boolean;
  placement: Placement | null;
}

export interface CursorEvent {
  x: number;
  y: number;
  far: boolean;
}

export interface DragEvent {
  phase: "start" | "move" | "release" | "glide" | "settled";
  /** Logical px/s. */
  vx: number;
  vy: number;
  /** How far below the press point the pointer is (logical px). */
  pull: number;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
  if (!IS_TAURI) return null;
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    console.error(`[astra] ${cmd} failed`, err);
    return null;
  }
}

export const bridge = {
  boot: () => call<BootInfo>("surface_boot"),
  setShape: (x: number, y: number, width: number, height: number) =>
    call<void>("surface_set_shape", { x, y, width, height }),
  press: () => call<void>("bubble_press"),
  setExpanded: (expanded: boolean) => call<void>("bubble_set_expanded", { expanded }),
  log: (level: "error" | "warn" | "info" | "debug", message: string) => call<void>("ui_log", { level, message }),
};

export type EventName =
  | "astra://placement"
  | "astra://cursor"
  | "astra://drag"
  | "astra://tap"
  | "astra://outside-press"
  | "astra://reveal";

export async function on<T>(name: EventName, handler: (payload: T) => void): Promise<() => void> {
  if (!IS_TAURI) return () => {};
  return listen<T>(name, (e) => handler(e.payload));
}
