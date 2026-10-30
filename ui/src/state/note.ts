// The quick note (ADR 0021): one text, kept by Rust in `state/note.json`. The
// page writes it back a moment after typing stops, never on every keystroke.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, noteBridge } from "../shared/bridge";

/** Typing stops this long before the note is written. */
export const SAVE_AFTER_MS = 500;
export const MAX_CHARS = 20_000;

export interface NoteStore {
  text: Accessor<string>;
  /** When it was last written (Unix ms); 0 for an empty note. */
  updatedAt: Accessor<number>;
  /** The note as typed; written after a pause. */
  edit(text: string): void;
  /** Writes now (the page is leaving); done once it is saved. */
  flush(): Promise<void>;
  /** Saves, then puts the note on the clipboard. */
  copy(): Promise<boolean>;
  clear(): void;
}

export function createNoteStore(): NoteStore {
  const [text, setText] = createSignal("");
  const [updatedAt, setUpdatedAt] = createSignal(0);
  let timer = 0;
  let dirty = false;
  void noteBridge.get().then((n) => {
    if (n && !dirty) {
      setText(n.text);
      setUpdatedAt(n.updatedAtMs);
    }
  });
  const write = async () => {
    window.clearTimeout(timer);
    timer = 0;
    if (!dirty) return;
    dirty = false;
    const t = text();
    if (!IS_TAURI) {
      setUpdatedAt(t ? Date.now() : 0);
      return;
    }
    const r = await noteBridge.set(t);
    if (r.ok) setUpdatedAt(r.value.updatedAtMs);
  };
  return {
    text,
    updatedAt,
    edit(t) {
      setText(t.length > MAX_CHARS ? t.slice(0, MAX_CHARS) : t);
      dirty = true;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => void write(), SAVE_AFTER_MS);
    },
    flush: write,
    async copy() {
      await write();
      if (!IS_TAURI) return navigator.clipboard?.writeText(text()).then(() => true, () => false) ?? false;
      return (await noteBridge.copy()) ?? false;
    },
    clear() {
      setText("");
      dirty = true;
      void write();
    },
  };
}
