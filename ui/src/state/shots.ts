// A new capture with what can be done with it (crates/astra-app/src/shots.rs):
// after Win+Shift+S or Print Screen — or a screen recording that was just
// saved — the drop opens on its thumbnail for a few seconds (Settings › Top ›
// "After a screenshot"). Only the newest one is kept.
//
// In a plain browser (`npm run dev`) `?shot` shows a screenshot on the
// clipboard, `?shot=file` one already saved, `?shot=video` a recording.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, shotBridge, type ShotPayload } from "../shared/bridge";

export interface ShotStore {
  current: Accessor<ShotPayload | null>;
  /** The thumbnail went (the drop closed): forgotten, here and in Rust. */
  dismiss(): void;
  copy(): Promise<"already" | "copied" | null>;
  edit(): Promise<boolean>;
  /** Where it was saved (null: it could not be). */
  save(): Promise<string | null>;
  /** A file of it for the chat or the phone. */
  file(): Promise<string | null>;
  open(reveal: boolean): Promise<boolean>;
  drag(): void;
}

/** Whether `next` is another capture than the one on show (an update of the
 *  same one — its file found, now on the clipboard — is not). */
export function isNewShot(had: ShotPayload | null, next: ShotPayload): boolean {
  return had?.id !== next.id;
}

/** The size of a capture as the drop says it: "1920 × 1080" (nothing when unknown). */
export function shotSize(s: Pick<ShotPayload, "width" | "height">): string {
  return s.width > 0 && s.height > 0 ? `${s.width} × ${s.height}` : "";
}

export type ShotAction = "copy" | "edit" | "send" | "ask" | "save" | "open" | "reveal";

/** The actions a capture offers, in order: a picture's (Save only while it
 *  is only on the clipboard), a recording's. */
export function shotActions(s: Pick<ShotPayload, "kind" | "path" | "copy">, can: { ask: boolean; send: boolean }): ShotAction[] {
  if (s.kind === "video") return ["open", "reveal", ...(can.send ? (["send"] as const) : [])];
  const out: ShotAction[] = s.copy ? ["copy", "edit"] : ["edit"];
  if (can.send) out.push("send");
  if (can.ask) out.push("ask");
  if (!s.path) out.push("save");
  return out;
}

/** A stand-in for the browser preview: a desktop with two windows. */
const PREVIEW_THUMB =
  "data:image/svg+xml," +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><defs><linearGradient id="g" x2="1" y2="1"><stop offset="0" stop-color="#0a84ff"/><stop offset=".55" stop-color="#5e5ce6"/><stop offset="1" stop-color="#ff375f"/></linearGradient></defs><rect width="320" height="180" fill="url(#g)"/><rect x="24" y="24" width="170" height="112" rx="10" fill="#fff" opacity=".9"/><rect x="38" y="40" width="96" height="8" rx="4" fill="#1c1c1e" opacity=".55"/><rect x="38" y="56" width="132" height="6" rx="3" fill="#1c1c1e" opacity=".25"/><rect x="38" y="68" width="118" height="6" rx="3" fill="#1c1c1e" opacity=".25"/><rect x="208" y="24" width="88" height="132" rx="10" fill="#fff" opacity=".45"/><rect x="0" y="164" width="320" height="16" fill="#000" opacity=".35"/></svg>',
  );

export function previewShot(kind: string | null): ShotPayload | null {
  if (kind === null) return null;
  const video = kind === "video";
  const file = video || kind === "file";
  return {
    id: 1,
    kind: video ? "video" : "image",
    name: video ? "Grabación 2026-12-04 153012.mp4" : file ? "Captura de pantalla 2026-12-04 153012.png" : "",
    path: file ? (video ? "C:/Users/me/Videos/ASTRA/Grabación 2026-12-04 153012.mp4" : "C:/Users/me/Pictures/Screenshots/Captura de pantalla 2026-12-04 153012.png") : null,
    thumb: PREVIEW_THUMB,
    clipboard: !video,
    width: 2560,
    height: 1440,
    durationMs: video ? 42_000 : null,
    audio: video,
    drag: true,
    copy: !video,
  };
}

export function createShotStore(onShot: (s: ShotPayload) => void): ShotStore {
  const [current, setCurrent] = createSignal<ShotPayload | null>(null);
  const follow = (s: ShotPayload | null) => {
    if (!s) return;
    const fresh = isNewShot(current(), s);
    setCurrent(s);
    if (fresh) onShot(s);
  };
  const unlisten = on<ShotPayload>("astra://shot", follow);
  onCleanup(() => void unlisten.then((f) => f()));
  void shotBridge.current().then((s) => s && setCurrent(s));
  const query = new URLSearchParams(location.search);
  if (!IS_TAURI && query.has("shot")) {
    const s = previewShot(query.get("shot") || "clip");
    if (s) queueMicrotask(() => follow(s));
  }
  const id = () => current()?.id ?? 0;
  return {
    current,
    dismiss() {
      const s = current();
      if (!s) return;
      setCurrent(null);
      void shotBridge.dismiss(s.id);
    },
    async copy() {
      const r = await shotBridge.copy(id());
      if (!r.ok) return IS_TAURI ? null : "already";
      setCurrent((s) => (s ? { ...s, clipboard: true } : s));
      return r.value;
    },
    async edit() {
      return (await shotBridge.edit(id())).ok;
    },
    async save() {
      const r = await shotBridge.save(id());
      if (!r.ok) return null;
      setCurrent((s) => (s ? { ...s, path: r.value, name: r.value.split(/[\\/]/).pop() ?? s.name } : s));
      return r.value;
    },
    async file() {
      const r = await shotBridge.file(id());
      return r.ok ? r.value : null;
    },
    async open(reveal) {
      return (await shotBridge.open(id(), reveal)).ok;
    },
    drag() {
      void shotBridge.drag(id());
    },
  };
}
