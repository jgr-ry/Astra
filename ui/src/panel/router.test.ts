import { describe, expect, it } from "vitest";
import { availableViews, chooseView, DEFAULT_PAGES, stepView, type PageId, type PageSetting } from "./router";

const none = { approval: false, agent: false, media: false };

describe("view router", () => {
  it("orders agent work, then what is playing, and always keeps the clock", () => {
    expect(availableViews({ ...none, agent: true, media: true })).toEqual(["agent", "media", "clock", "system", "chat"]);
    expect(availableViews({ ...none, media: true })).toEqual(["media", "clock", "system", "chat"]);
    expect(availableViews(none)).toEqual(["clock", "system", "chat"]);
  });
  it("shows connected integrations after what is playing", () => {
    expect(availableViews({ ...none, media: true, integrations: true })).toEqual(["media", "integrations", "clock", "system", "chat"]);
  });
  it("gives a permission request the whole panel", () => {
    const v = availableViews({ approval: true, agent: true, media: true });
    expect(v).toEqual(["approval"]);
    expect(chooseView(v, "media")).toBe("approval");
  });
  it("gives Claude's questions the whole panel, after a permission request", () => {
    const v = availableViews({ ...none, question: true, agent: true });
    expect(v).toEqual(["question"]);
    expect(chooseView(v, "palette")).toBe("question");
    expect(availableViews({ ...none, approval: true, question: true })).toEqual(["approval"]);
  });
  it("opens the palette on demand, but never over a permission request", () => {
    expect(chooseView(availableViews(none), "palette")).toBe("palette");
    expect(chooseView(availableViews({ ...none, approval: true }), "palette")).toBe("approval");
  });
  it("keeps the user's pick only while it exists", () => {
    const both = availableViews({ ...none, media: true });
    expect(chooseView(both, null)).toBe("media");
    expect(chooseView(both, "clock")).toBe("clock");
    expect(chooseView(availableViews(none), "media")).toBe("clock");
  });
  it("pages within the ends", () => {
    const both = availableViews({ ...none, media: true });
    expect(stepView(both, "media", 1)).toBe("clock");
    expect(stepView(both, "chat", 1)).toBe("chat");
    expect(stepView(both, "clock", -1)).toBe("media");
  });

  it("a note from an automation comes first, but never over a permission request", () => {
    expect(availableViews({ approval: false, agent: true, media: true, notice: true })[0]).toBe("notice");
    expect(availableViews({ approval: true, agent: false, media: false, notice: true })).toEqual(["approval"]);
  });

  it("features switched off leave the drop; the clock always stays", () => {
    expect(availableViews({ ...none, system: false, chat: false })).toEqual(["clock"]);
    expect(availableViews({ ...none, notifications: true })).toEqual(["notifications", "clock", "system", "chat"]);
  });

  it("follows the user's order and leaves hidden pages out", () => {
    const pages = (ids: [PageId, boolean][]): PageSetting[] => ids.map(([id, visible]) => ({ id, visible }));
    const mine = pages([["chat", true], ["media", true], ["clock", false], ["agent", true], ["system", false], ["notifications", true], ["integrations", true]]);
    expect(availableViews({ ...none, media: true, agent: true }, mine)).toEqual(["chat", "media", "agent"]);
    // Notes and permission requests still come first, whatever the order.
    expect(availableViews({ ...none, media: true, notice: true }, mine)[0]).toBe("notice");
    expect(availableViews({ ...none, approval: true, media: true }, mine)).toEqual(["approval"]);
    // Everything hidden or unavailable: the clock, so the panel is never empty.
    const allHidden = DEFAULT_PAGES.map((p) => ({ ...p, visible: false }));
    expect(availableViews({ ...none, media: true }, allHidden)).toEqual(["clock"]);
    expect(availableViews({ ...none, notice: true }, allHidden)).toEqual(["notice"]);
  });
});
