// Typed bridge to the Rust side. In a plain browser (`npm run dev`) every call is
// a no-op, so the bodies can be iterated on without building the app.
//
// Types mirror crates/astra-app/src/{commands,surface}.rs. They are written by
// hand for M1; generating them from Rust (ts-rs) is tracked in docs/dev/M1.md.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type Dock =
  | "free" | "left" | "right" | "top" | "bottom"
  | "top-left" | "top-right" | "bottom-left" | "bottom-right";

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Placement {
  dock: Dock;
  /** Monitor work area / bounds in window-logical pixels. */
  work: Rect;
  bounds: Rect;
  scale: number;
  windowSize: number;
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
  placement: Placement | null;
}

export interface CursorEvent {
  x: number;
  y: number;
  far: boolean;
}

export interface DragEvent {
  phase: "start" | "move" | "release" | "snap" | "settled";
  vx: number;
  vy: number;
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
