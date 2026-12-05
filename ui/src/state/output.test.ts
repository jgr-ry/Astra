import { describe, expect, it } from "vitest";
import type { SoundOutput } from "../shared/bridge";
import { markCurrent, otherOutputs, sampleOutputs, shortName } from "./output";

const out = (id: string, name: string, current = false): SoundOutput => ({ id, name, kind: "speakers", current });

describe("sound outputs", () => {
  it("offer every output but the one in use, and mark a new one at once", () => {
    const list = sampleOutputs();
    expect(otherOutputs(list).map((o) => o.id)).toEqual(["speakers", "headphones"]);
    const after = markCurrent(list, "speakers");
    expect(after.filter((o) => o.current).map((o) => o.id)).toEqual(["speakers"]);
    expect(otherOutputs(after).map((o) => o.id)).toEqual(["headphones", "airpods"]);
    expect(list.find((o) => o.current)?.id, "the list itself is left as it was").toBe("airpods");
  });

  it("chips say the short name unless two outputs would read the same", () => {
    const list = [
      out("a", "Altavoces (Realtek(R) Audio)"),
      out("b", "LG ULTRAGEAR (NVIDIA High Definition Audio)"),
      out("c", "AirPods Pro"),
    ];
    expect(list.map((o) => shortName(list, o))).toEqual(["Altavoces", "LG ULTRAGEAR", "AirPods Pro"]);
    const twins = [out("a", "Altavoces (Realtek(R) Audio)"), out("b", "Altavoces (USB Audio)")];
    expect(twins.map((o) => shortName(twins, o))).toEqual(["Altavoces (Realtek(R) Audio)", "Altavoces (USB Audio)"]);
    expect(shortName([], out("x", "(Bluetooth)"))).toBe("(Bluetooth)");
  });
});
