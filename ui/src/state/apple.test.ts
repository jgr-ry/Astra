import { describe, expect, it } from "vitest";
import { batteriesOf, nextCard, sampleCard } from "./airpods";
import { hostOf, maskToken, samplePush } from "./shortcut";
import { dropDestination, dropZones } from "./dropSend";
import { chooseView } from "../panel/router";

describe("AirPods card", () => {
  it("an update changes the card on show, never brings back one gone", () => {
    const a = sampleCard("pro")!;
    expect(nextCard(null, a)).toEqual({ card: a, isNew: true });
    const upd = { ...a, update: true, case: { percent: 70, charging: true } };
    expect(nextCard(a, upd)).toEqual({ card: upd, isNew: false });
    expect(nextCard(null, upd)).toEqual({ card: null, isNew: false });
    expect(nextCard({ ...a, id: 9 }, upd).card?.id).toBe(9);
    // A new card replaces whatever was there.
    expect(nextCard(a, { ...a, id: 2 }).isNew).toBe(true);
  });

  it("buds and case, or the one battery of headphones", () => {
    expect(
      batteriesOf(sampleCard("pro")!).map((b) => [b.id, b.percent, b.charging]),
    ).toEqual([
      ["left", 100, true],
      ["right", 90, true],
      ["case", 60, true],
    ]);
    expect(batteriesOf(sampleCard("gen3")!)[1]).toEqual({
      id: "right",
      percent: null,
      charging: false,
      age: null,
    });
    expect(batteriesOf(sampleCard("max")!)).toEqual([
      { id: "single", percent: 70, charging: false, age: null },
    ]);
  });

  it("a battery heard a while ago keeps its age", () => {
    const old = batteriesOf(sampleCard("old")!);
    expect(old.map((b) => [b.id, b.percent, b.age])).toEqual([
      ["left", 70, null],
      ["right", 100, null],
      ["case", 50, 12],
    ]);
  });
});

describe("AirPods pill and noise control", () => {
  it("the pill is one alert per model, wide, and leaves before its time is up", async () => {
    const { HUD_LEAVE_MS, HUD_MS, hudWidth, nextHud, sampleHud } = await import("./hud");
    const pill = sampleHud("airpods")!;
    expect(pill.kind).toBe("airpods");
    expect(hudWidth(pill)).toBe("lyric");
    expect(HUD_LEAVE_MS).toBeLessThan(HUD_MS.airpods / 4);
    const a = nextHud(null, pill, 0);
    // The same AirPods again (a battery changed): updated in place.
    expect(nextHud(a, sampleHud("airpods-old")!, 100).seq).toBe(a.seq);
    // Another model: a new alert.
    expect(nextHud(a, sampleHud("airpods-max")!, 100).seq).toBe(a.seq + 1);
    expect(batteriesOf(sampleHud("airpods-max") as Parameters<typeof batteriesOf>[0]).map((b) => b.id)).toEqual(["single"]);
  });

  it("noise modes are offered only once usable, in the iPhone's order", async () => {
    const { sampleNoise, shownModes, usable } = await import("./noise");
    const s = sampleNoise();
    expect(usable(s)).toBe(true);
    expect(shownModes(s)).toEqual(["off", "transparency", "adaptive", "anc"]);
    expect(usable({ ...s, supported: false })).toBe(false);
    expect(usable({ ...s, device: null })).toBe(false);
    expect(usable({ ...s, modes: [] })).toBe(false);
    expect(shownModes({ ...s, modes: ["off", "anc", "transparency"] })).toEqual(["off", "transparency", "anc"]);
  });
});

describe("Shortcuts", () => {
  it("shows a link's host plainly", () => {
    expect(hostOf("https://www.youtube.com/watch?v=1")).toBe("youtube.com");
    expect(hostOf("http://192.168.1.5:8080/x")).toBe("192.168.1.5:8080");
    expect(samplePush("link")?.kind).toBe("link");
  });

  it("masks the token in Settings", () => {
    expect(maskToken(null)).toBe("—");
    expect(maskToken("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ")).toBe(
      "abcd••••••••NOPQ",
    );
    expect(maskToken("short")).toBe("•••••");
  });
});

describe("files dropped on the island", () => {
  it("go where the pointer lets go, among what is on", () => {
    const all = dropZones({ tray: true, chat: true, phone: true });
    expect(all).toEqual(["tray", "chat", "phone"]);
    expect(dropDestination("phone", null, all)).toBe("phone");
    expect(dropDestination("chat", "phone", all)).toBe("chat");
    // Let go between two: the last one hovered.
    expect(dropDestination(null, "phone", all)).toBe("phone");
    // On none: the tray, which only keeps them (nothing leaves the PC).
    expect(dropDestination(null, null, all)).toBe("tray");
  });
  it("never go to something switched off", () => {
    const noTray = dropZones({ tray: false, chat: true, phone: true });
    expect(dropDestination(null, null, noTray)).toBe("chat");
    expect(dropDestination("tray", null, noTray)).toBe("chat");
    expect(dropDestination("chat", "chat", dropZones({ tray: false, chat: false, phone: true }))).toBe("phone");
    expect(dropDestination("tray", "chat", dropZones({ tray: false, chat: false, phone: false }))).toBeNull();
  });
});

describe("cards told once", () => {
  it("show while they are there", () => {
    const av = ["media", "clock"] as const;
    expect(chooseView([...av], "airpods", { airpods: true })).toBe("airpods");
    expect(chooseView([...av], "airpods")).toBe("media");
    expect(chooseView([...av], "shortcut", { shortcut: true })).toBe(
      "shortcut",
    );
    expect(chooseView([...av], "dropTarget")).toBe("dropTarget");
    // Never over a permission request.
    expect(chooseView(["approval"], "dropTarget")).toBe("approval");
  });
});
