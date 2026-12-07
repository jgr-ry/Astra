// «Favorito en Apple Music» (Settings › iPhone › iCloud, off by default): a
// ♥ in Music while Apple Music for Windows plays. Windows' media session has
// no "like" command, so Rust presses Apple Music's own Favorite button
// through UI Automation (crates/astra-core/src/apple_music.rs); when the
// button is not found (another version, the window closed to the tray) the
// heart does not show. Asked again a moment after each new song (the app
// redraws its bar then). The browser preview: `?media&applemusic`
// (`=on`: already a favourite; `=unknown`: a button that does not say).

import { createEffect, createSignal, on, onCleanup, type Accessor } from "solid-js";
import { appleMusicBridge, IS_TAURI, type FavoriteState } from "../shared/bridge";
import type { MediaStore } from "./media";

/** Apple Music for Windows' AppUserModelID starts so (lower case). */
const PACKAGE = "appleinc.applemusicwin_";

/** Whether a media session is Apple Music for Windows' (not iTunes, not a browser). */
export function isAppleMusic(appId: string | null | undefined): boolean {
  const id = (appId ?? "").trim().toLowerCase();
  return id.startsWith(PACKAGE) || id === "applemusic.exe" || id.endsWith("\\applemusic.exe");
}

/** What the heart shows: hidden, filled, empty, or empty because the button does not say. */
export type Heart = "hidden" | "on" | "off" | "unknown";

export function heartOf(state: FavoriteState | null): Heart {
  if (!state?.available) return "hidden";
  return state.on === true ? "on" : state.on === false ? "off" : "unknown";
}

/** A moment after a new song, before asking (Apple Music redraws its bar). */
export const ASK_AFTER_MS = 700;

export interface FavoriteStore {
  heart: Accessor<Heart>;
  busy: Accessor<boolean>;
  /** Grows with each press that worked: the heart pops. */
  pops: Accessor<number>;
  toggle(): Promise<void>;
}

/** The preview's state (`?applemusic`, `=on`, `=unknown`). */
function previewState(): FavoriteState | null {
  const q = new URLSearchParams(location.search).get("applemusic");
  if (q === null) return null;
  return { available: true, on: q === "unknown" ? null : q === "on" };
}

export function createFavoriteStore(media: MediaStore, enabled: Accessor<boolean>): FavoriteStore {
  const [state, setState] = createSignal<FavoriteState | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [pops, setPops] = createSignal(0);
  const wanted = () => enabled() && isAppleMusic(media.info()?.appId);
  const track = () => (wanted() ? `${media.info()?.title ?? ""}\u0001${media.info()?.artist ?? ""}` : null);

  createEffect(
    on(track, (key) => {
      if (key === null) return setState(null);
      if (!IS_TAURI) return setState(previewState());
      const timer = window.setTimeout(() => {
        void appleMusicBridge.favorite().then((s) => {
          if (track() === key) setState(s);
        });
      }, ASK_AFTER_MS);
      onCleanup(() => window.clearTimeout(timer));
    }),
  );

  return {
    heart: () => (wanted() ? heartOf(state()) : "hidden"),
    busy,
    pops,
    async toggle() {
      if (busy() || !wanted()) return;
      if (!IS_TAURI) {
        const s = state();
        setState({ available: true, on: s?.on === null ? null : !s?.on });
        setPops((n) => n + 1);
        return;
      }
      setBusy(true);
      const r = await appleMusicBridge.toggle();
      setBusy(false);
      if (r.ok) {
        setState(r.value);
        setPops((n) => n + 1);
      } else {
        // The button is gone (the window closed): the heart goes.
        setState(null);
      }
    },
  };
}
