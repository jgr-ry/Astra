// A browser download going on (M-5), as Rust follows it in the Downloads
// folder (`astra://downloading`, at most twice a second, nothing at rest).
// When it finishes the pill shows a short check, then lets go; the Files page
// gets the file the usual way.
//
// In a plain browser `?downloading` fakes one that grows (and `?downloaded`
// one that just finished).

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, type Downloading } from "../shared/bridge";

/** How long the check of a finished download stays. */
export const DONE_MS = 2400;

export interface DownloadingStore {
  now: Accessor<Downloading | null>;
}

export function createDownloadingStore(): DownloadingStore {
  const [now, setNow] = createSignal<Downloading | null>(null);
  let clear: ReturnType<typeof setTimeout> | undefined;
  const follow = (d: Downloading | null) => {
    clearTimeout(clear);
    setNow(d);
    if (d?.done) clear = setTimeout(() => setNow((x) => (x?.done ? null : x)), DONE_MS);
  };
  const unlisten = on<Downloading | null>("astra://downloading", follow);
  onCleanup(() => {
    clearTimeout(clear);
    void unlisten.then((f) => f());
  });
  const q = !IS_TAURI ? new URLSearchParams(location.search) : null;
  if (q?.has("downloading")) {
    // 340 MB so far, growing at 12 MB/s (twice a second, like Rust).
    let bytes = 340 * 1024 * 1024;
    const speed = 12 * 1024 * 1024;
    setNow({ name: "ubuntu-24.04.1-desktop-amd64.iso", bytes, speed, count: 1, done: false });
    const id = window.setInterval(() => {
      bytes += speed / 2;
      setNow({ name: "ubuntu-24.04.1-desktop-amd64.iso", bytes, speed, count: 1, done: false });
    }, 500);
    onCleanup(() => window.clearInterval(id));
  } else if (q?.has("downloaded")) {
    setNow({ name: "Factura octubre.pdf", bytes: 180_000, speed: 0, count: 1, done: true });
  }
  return { now };
}
