// Which apps are using the camera or the microphone (crates/astra-app/src/in_use.rs):
// the green or yellow dot of the notch and the island, and the list a click
// on it shows.
//
// In a plain browser (`npm run dev`), `?inuse=camera` or `?inuse=mic` fakes one.

import { createSignal, type Accessor } from "solid-js";
import { inUseBridge, IS_TAURI, on, type InUse } from "../shared/bridge";

export interface InUseStore {
  now: Accessor<InUse>;
  /** The dot: green for the camera (it means the microphone too, as on the
   *  iPhone), yellow for the microphone alone; null when nothing is in use. */
  dot: Accessor<"camera" | "mic" | null>;
  dispose(): void;
}

export function createInUseStore(): InUseStore {
  const [now, setNow] = createSignal<InUse>({ camera: [], microphone: [] });
  const unlisten = on<InUse>("astra://in-use", setNow);
  void inUseBridge.snapshot().then((n) => n && setNow(n));
  if (!IS_TAURI) {
    const q = new URLSearchParams(location.search).get("inuse");
    if (q === "camera") setNow({ camera: [{ name: "Discord", exe: null, package: null }], microphone: [{ name: "Discord", exe: null, package: null }] });
    if (q === "mic") setNow({ camera: [], microphone: [{ name: "Google Chrome", exe: null, package: null }, { name: "Discord", exe: null, package: null }] });
  }
  const dot = () => (now().camera.length > 0 ? "camera" : now().microphone.length > 0 ? "mic" : null);
  return { now, dot, dispose: () => void unlisten.then((f) => f()) };
}
