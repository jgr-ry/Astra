// The phone (ADR 0015): what LocalSend is doing, as Rust tells it
// (`astra://phone`), and the device picker for sending from the Files page.
// `?phone=<state>` in a plain browser fakes one.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, phoneBridge, type PhoneActivity, type PhoneDevice, type PhonePayload } from "../shared/bridge";

const OFF: PhonePayload = { on: false, name: "", error: null, activity: null, folder: null, pin: false };

export interface PhoneStore {
  payload: Accessor<PhonePayload>;
  activity: Accessor<PhoneActivity | null>;
  /** Files waiting for a device to be picked (sending from the Files page). */
  picking: Accessor<string[] | null>;
  devices: Accessor<PhoneDevice[] | null>;
  searching: Accessor<boolean>;
  /** Something to show in the drop. */
  busy: () => boolean;
  pick: (paths: string[]) => void;
  search: () => Promise<void>;
  send: (device: string) => Promise<string | null>;
  answer: (accept: boolean) => void;
  /** Cancel a transfer, or close what is shown. */
  close: () => void;
}

/** A new offer or message: the drop opens on it. */
const asks = (a: PhoneActivity | null) => a?.state === "offer" || a?.state === "message";

export function createPhoneStore(onAsk: () => void): PhoneStore {
  const [payload, setPayload] = createSignal<PhonePayload>(OFF);
  const [picking, setPicking] = createSignal<string[] | null>(null);
  const [devices, setDevices] = createSignal<PhoneDevice[] | null>(null);
  const [searching, setSearching] = createSignal(false);
  const apply = (p: PhonePayload) => {
    const before = payload().activity;
    setPayload(p);
    const now = p.activity;
    if (asks(now) && (!asks(before) || (before && now && "id" in before && "id" in now && before.id !== now.id))) onAsk();
    // A transfer started: the picker's work is done.
    if (now?.state === "sending") setPicking(null);
  };
  const unlisten = on<PhonePayload>("astra://phone", apply);
  void phoneBridge.status().then((p) => p && setPayload(p));
  onCleanup(() => void unlisten.then((f) => f()));

  // `?phonesend`: sending, 45 % there (the closed drop's ring).
  const demo = !IS_TAURI ? (new URLSearchParams(location.search).has("phonesend") ? "sendingHalf" : new URLSearchParams(location.search).get("phone")) : null;
  if (demo) {
    const base: PhonePayload = { ...OFF, on: true, name: "PC-de-Jose", folder: "C:\\Users\\jose\\Downloads\\ASTRA" };
    const activity: Record<string, PhoneActivity> = {
      offer: {
        state: "offer",
        id: "o",
        from: "iPhone de Jose",
        model: "iPhone",
        files: [
          { name: "IMG_2041.HEIC", size: 2_400_000, kind: "image/heic" },
          { name: "IMG_2042.HEIC", size: 2_100_000, kind: "image/heic" },
          { name: "Factura octubre.pdf", size: 180_000, kind: "application/pdf" },
        ],
        count: 3,
        total: 4_680_000,
      },
      message: { state: "message", id: "m", from: "iPhone de Jose", text: "https://www.youtube.com/watch?v=dQw4w9WgXcQ" },
      receiving: { state: "receiving", id: "r", from: "iPhone de Jose", count: 3, done: 1, bytes: 2_900_000, total: 4_680_000 },
      received: { state: "received", from: "iPhone de Jose", count: 3, missed: 0, path: null },
      sending: { state: "sending", id: "s", to: "iPhone de Jose", count: 2, done: 0, bytes: 0, total: 9_000_000, waiting: true },
      sendingHalf: { state: "sending", id: "s", to: "iPhone de Jose", count: 2, done: 0, bytes: 4_050_000, total: 9_000_000, waiting: false },
      sent: { state: "sent", to: "iPhone de Jose", count: 2 },
      failed: { state: "failed", reason: "rejected", to: "iPhone de Jose" },
    };
    if (demo === "pick") {
      setPicking(["C:\\x.png"]);
      setDevices([{ id: "A", name: "iPhone de Jose", model: "iPhone", kind: "mobile" }]);
      setPayload(base);
    } else setPayload({ ...base, activity: activity[demo] ?? null });
  }

  return {
    payload,
    activity: () => payload().activity,
    picking,
    devices,
    searching,
    busy: () => payload().activity !== null || picking() !== null,
    pick(paths) {
      // A finished card (received, sent, a message) gives way to the picker.
      const a = payload().activity;
      if (a && ["received", "sent", "failed", "message"].includes(a.state)) {
        void phoneBridge.cancel();
        setPayload({ ...payload(), activity: null });
      }
      setDevices(null);
      setPicking(paths);
      void this.search();
    },
    async search() {
      setSearching(true);
      const list = await phoneBridge.devices();
      setSearching(false);
      if (list) setDevices(list);
      else if (IS_TAURI) setDevices([]);
    },
    async send(device) {
      const paths = picking();
      if (!paths) return null;
      const r = await phoneBridge.send(device, paths);
      if (r.ok) {
        setPicking(null);
        return null;
      }
      return r.error;
    },
    answer(accept) {
      const a = payload().activity;
      if (a?.state === "offer") void phoneBridge.answer(a.id, accept);
    },
    close() {
      // The picker shows only with nothing else on: that is what Close closes.
      if (picking() && !payload().activity) {
        setPicking(null);
        return;
      }
      setPicking(null);
      void phoneBridge.cancel();
      // A demo has no Rust to clear it.
      if (!IS_TAURI) setPayload({ ...payload(), activity: null });
    },
  };
}
