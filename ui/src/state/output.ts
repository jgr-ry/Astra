// "Salida de sonido": the devices the sound can go out through (speakers,
// headphones, AirPods), for the Sound page's "Salida" and the palette's
// "Sonido por …". Read when asked (the palette opening, the Sound page while
// it shows); nothing is read while neither is open. Choosing one makes it the
// system's default; the quick alert "Ahora suena por …" comes from Rust.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, soundBridge, type SoundOutput } from "../shared/bridge";

export interface OutputStore {
  /** The outputs, the current one marked (empty: off, or none to read here). */
  list: Accessor<SoundOutput[]>;
  /** Reads them again. */
  refresh: () => Promise<void>;
  /** The sound out through `id` from now on; false if it could not be. */
  choose: (id: string) => Promise<boolean>;
}

/** Three outputs for the browser preview (`?sound`, `?outputs`). */
export function sampleOutputs(): SoundOutput[] {
  return [
    { id: "speakers", name: "Altavoces (Realtek(R) Audio)", kind: "speakers", current: false },
    { id: "headphones", name: "Auriculares", kind: "headphones", current: false },
    { id: "airpods", name: "AirPods Pro de Jose", kind: "headphones", current: true },
  ];
}

/** The outputs to offer elsewhere: every one but where the sound goes now. */
export function otherOutputs(list: SoundOutput[]): SoundOutput[] {
  return list.filter((o) => !o.current);
}

/** A chip's label: the name before its bracket ("Altavoces" for "Altavoces
 *  (Realtek(R) Audio)", "LG ULTRAGEAR" for a screen), unless another output
 *  starts the same way (two sound cards' "Altavoces"): then the whole name. */
export function shortName(list: SoundOutput[], o: SoundOutput): string {
  const head = (name: string) => {
    const i = name.indexOf(" (");
    return (i > 0 ? name.slice(0, i) : name).trim();
  };
  const mine = head(o.name);
  if (!mine) return o.name;
  const clash = list.some((x) => x.id !== o.id && head(x.name).toLowerCase() === mine.toLowerCase());
  return clash ? o.name : mine;
}

/** `list` with `id` as the current one (as soon as it is tapped). */
export function markCurrent(list: SoundOutput[], id: string): SoundOutput[] {
  return list.map((o) => ({ ...o, current: o.id === id }));
}

export function createOutputStore(enabled: Accessor<boolean>): OutputStore {
  const preview = !IS_TAURI && /[?&](sound|outputs)\b/.test(location.search);
  const [list, setList] = createSignal<SoundOutput[]>(preview ? sampleOutputs() : []);
  // A read that was asked before a choice must not undo it when it lands.
  let generation = 0;
  const refresh = async () => {
    if (!enabled()) {
      setList([]);
      return;
    }
    if (preview) return;
    const asked = ++generation;
    const read = await soundBridge.outputs();
    if (asked === generation) setList(read ?? []);
  };
  const choose = async (id: string) => {
    if (!enabled() || !list().some((o) => o.id === id)) return false;
    setList((l) => markCurrent(l, id));
    if (preview) return true;
    const asked = ++generation;
    const r = await soundBridge.setOutput(id);
    if (asked !== generation) return r.ok;
    if (r.ok) setList(r.value);
    else void refresh();
    return r.ok;
  };
  return { list: () => (enabled() ? list() : []), refresh, choose };
}
