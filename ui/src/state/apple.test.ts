import { describe, expect, it } from "vitest";
import { batteriesOf, nextCard, sampleCard } from "./airpods";
import { hostOf, maskToken, samplePush } from "./shortcut";
import { dropDestination } from "./dropSend";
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
    expect(batteriesOf(sampleCard("pro")!).map((b) => [b.id, b.percent, b.charging])).toEqual([
      ["left", 100, true],
      ["right", 90, true],
      ["case", 60, true],
    ]);
    expect(batteriesOf(sampleCard("gen3")!)[1]).toEqual({ id: "right", percent: null, charging: false });
    expect(batteriesOf(sampleCard("max")!)).toEqual([{ id: "single", percent: 70, charging: false }]);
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
    expect(maskToken("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ")).toBe("abcd••••••••NOPQ");
    expect(maskToken("short")).toBe("•••••");
  });
});

describe("files dropped on the island", () => {
  it("go where the pointer lets go, among what is on", () => {
    expect(dropDestination("phone", null, true, true)).toBe("phone");
    expect(dropDestination("chat", "phone", true, true)).toBe("chat");
    expect(dropDestination(null, "phone", true, true)).toBe("phone");
    // Neither under the pointer nor hovered: the chat, as before.
    expect(dropDestination(null, null, true, true)).toBe("chat");
    // Without the chat, everything goes to the phone.
    expect(dropDestination("chat", null, false, true)).toBe("phone");
    expect(dropDestination(null, null, false, false)).toBe(null);
  });
});

describe("cards told once", () => {
  it("show while they are there", () => {
    const av = ["media", "clock"] as const;
    expect(chooseView([...av], "airpods", false, false, false, false, false, true)).toBe("airpods");
    expect(chooseView([...av], "airpods", false, false, false, false, false, false)).toBe("media");
    expect(chooseView([...av], "shortcut", false, false, false, false, false, false, true)).toBe("shortcut");
    expect(chooseView([...av], "dropTarget")).toBe("dropTarget");
    // Never over a permission request.
    expect(chooseView(["approval"], "dropTarget")).toBe("approval");
  });
});
