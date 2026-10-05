// One owner of the drop's keyboard at a time.
//
// A view takes the keyboard to type (chat, palette, a question's own answer, a
// clicked permission card) and gives it back when done. Views overlap while
// one leaves and the next arrives (the panel's exit transition): a give-back
// from a view that is no longer the owner is ignored, so the leaving view can
// never take the keyboard away from the one that just took it — Rust would
// hand focus back to the previous app and the new field would go deaf.

import { chatBridge } from "./bridge";

export interface KeyboardOwner {
  /** Take the keyboard (the drop becomes focusable). */
  claim(): void;
  /** Give it back, only if this owner still has it. */
  release(): void;
  /** This owner has the keyboard now. */
  held(): boolean;
}

export interface Keyboard {
  owner(name: string): KeyboardOwner;
}

/** A keyboard over `set` (Rust's `surface_set_focusable`, or a test double). */
export function createKeyboard(set: (focusable: boolean) => void): Keyboard {
  let current: symbol | null = null;
  return {
    owner(name) {
      const me = Symbol(name);
      return {
        claim() {
          current = me;
          set(true);
        },
        release() {
          if (current !== me) return;
          current = null;
          set(false);
        },
        held: () => current === me,
      };
    },
  };
}

export const keyboard: Keyboard = createKeyboard((on) => void chatBridge.setFocusable(on));
