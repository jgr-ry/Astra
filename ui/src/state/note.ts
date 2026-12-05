// The quick note (ADR 0021): one text, kept by Rust in `state/note.json`. The
// page writes it back a moment after typing stops, never on every keystroke.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, noteBridge, personalityBridge } from "../shared/bridge";

/** Typing stops this long before the note is written. */
export const SAVE_AFTER_MS = 500;
export const MAX_CHARS = 20_000;

export interface NoteStore {
  text: Accessor<string>;
  /** When it was last written (Unix ms); 0 for an empty note. */
  updatedAt: Accessor<number>;
  /** The last write failed: the text is kept and tried again on the next
   *  change or when the page leaves. */
  failed: Accessor<boolean>;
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
  const [failed, setFailed] = createSignal(false);
  let timer = 0;
  let dirty = false;
  let counted = false;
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
    setFailed(!r.ok);
    if (r.ok) setUpdatedAt(r.value.updatedAtMs);
    // Not written (a full disk, a guarded folder): still to save, not lost.
    else dirty = true;
    // An achievement: the first note written (once per start; Rust counts it).
    if (r.ok && t.trim() && !counted) {
      counted = true;
      void personalityBridge.bump("note");
    }
  };
  return {
    text,
    updatedAt,
    failed,
    edit(t) {
      setText(t.length > MAX_CHARS ? t.slice(0, MAX_CHARS) : t);
      dirty = true;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => void write(), SAVE_AFTER_MS);
    },
    flush: write,
    async copy() {
      await write();
      // Rust copies the note as saved: not written, it would be an older one.
      if (failed()) return false;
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
