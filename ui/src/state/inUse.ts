// Which apps are using the camera or the microphone (crates/astra-app/src/in_use.rs):
// the green or yellow dot of the notch and the island, and the list a click
// on it shows.
//
// In a plain browser (`npm run dev`), `?inuse=camera` or `?inuse=mic` fakes
// one; `?call` fakes a call started 12 minutes ago (`?call=Teams`: in Teams).

import { createSignal, type Accessor } from "solid-js";
import { inUseBridge, IS_TAURI, on, type InUse } from "../shared/bridge";

export interface InUseStore {
  now: Accessor<InUse>;
  /** The dot: green for the camera (it means the microphone too, as on the
   *  iPhone), yellow for the microphone alone; null when nothing is in use. */
  dot: Accessor<"camera" | "mic" | null>;
  /** When the drop first saw `name` using a device, while it still does (Unix
   *  ms): where Windows' record gives no start (Linux), a call counts from it. */
  firstSeen(name: string): number | undefined;
  dispose(): void;
}

export function createInUseStore(): InUseStore {
  const [now, setNowRaw] = createSignal<InUse>({ camera: [], microphone: [] });
  const seen = new Map<string, number>();
  const setNow = (n: InUse) => {
    const names = new Set([...n.camera, ...n.microphone].map((u) => u.name));
    for (const name of [...seen.keys()]) if (!names.has(name)) seen.delete(name);
    for (const name of names) if (!seen.has(name)) seen.set(name, Date.now());
    setNowRaw(n);
  };
  const unlisten = on<InUse>("astra://in-use", setNow);
  void inUseBridge.snapshot().then((n) => n && setNow(n));
  if (!IS_TAURI) {
    const q = new URLSearchParams(location.search).get("inuse");
    if (q === "camera") setNow({ camera: [{ name: "Discord", exe: null, package: null }], microphone: [{ name: "Discord", exe: null, package: null }] });
    if (q === "mic") setNow({ camera: [], microphone: [{ name: "Google Chrome", exe: null, package: null }, { name: "Discord", exe: null, package: null }] });
    const call = new URLSearchParams(location.search).get("call");
    if (call !== null) {
      // `?call=Teams`, `?call=Zoom`: that app (Discord by default).
      const name = call || "Discord";
      setNow({ camera: [], microphone: [{ name, exe: null, package: null, sinceMs: Date.now() - (12 * 60 + 34) * 1000 }] });
    }
  }
  const dot = () => (now().camera.length > 0 ? "camera" : now().microphone.length > 0 ? "mic" : null);
  return { now, dot, firstSeen: (name) => seen.get(name), dispose: () => void unlisten.then((f) => f()) };
}
