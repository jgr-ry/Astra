// Bluetooth devices under 20 % battery (M-5), as Rust reads them every 10
// minutes while the item is on (`astra://low-battery`). Only devices that
// report a level: on a PC where none does, the list stays empty.
//
// In a plain browser `?lowbattery` fakes a controller at 15 %.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { deviceBatteryBridge, IS_TAURI, on, type LowDevice } from "../shared/bridge";

export interface DeviceBatteryStore {
  /** Lowest first. */
  low: Accessor<LowDevice[]>;
}

export function createDeviceBatteryStore(): DeviceBatteryStore {
  const [low, setLow] = createSignal<LowDevice[]>([]);
  const follow = (l: LowDevice[] | null) => l && setLow(l);
  const unlisten = on<LowDevice[]>("astra://low-battery", follow);
  void deviceBatteryBridge.low().then(follow);
  onCleanup(() => void unlisten.then((f) => f()));
  if (!IS_TAURI && new URLSearchParams(location.search).has("lowbattery")) setLow([{ name: "Mando", percent: 15 }]);
  return { low };
}
