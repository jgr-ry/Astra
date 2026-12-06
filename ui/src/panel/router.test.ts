import { describe, expect, it } from "vitest";
import {
  availableViews,
  chooseView,
  DEFAULT_PAGES,
  dotsUnder,
  pageDirection,
  stepView,
  tapChoice,
  type PageId,
  type PageSetting,
} from "./router";

const none = { approval: false, agent: false, media: false };

describe("view router", () => {
  it("orders agent work, then what is playing, and always keeps the clock, the timer and the note", () => {
    expect(availableViews({ ...none, agent: true, media: true })).toEqual([
      "agent",
      "media",
      "clock",
      "timer",
      "note",
      "system",
      "chat",
    ]);
    expect(availableViews({ ...none, media: true })).toEqual([
      "media",
      "clock",
      "timer",
      "note",
      "system",
      "chat",
    ]);
    expect(availableViews(none)).toEqual([
      "clock",
      "timer",
      "note",
      "system",
      "chat",
    ]);
  });
  it("shows connected integrations after what is playing", () => {
    expect(
      availableViews({ ...none, media: true, integrations: true }),
    ).toEqual([
      "media",
      "integrations",
      "clock",
      "timer",
      "note",
      "system",
      "chat",
    ]);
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
    expect(availableViews({ ...none, approval: true, question: true })).toEqual(
      ["approval"],
    );
  });
  it("opens the palette on demand, but never over a permission request", () => {
    expect(chooseView(availableViews(none), "palette")).toBe("palette");
    expect(
      chooseView(availableViews({ ...none, approval: true }), "palette"),
    ).toBe("approval");
  });
  it("shows who uses the camera and the microphone when the dot is clicked, never over a permission request", () => {
    const v = availableViews({ ...none, media: true, inUse: true });
    // A page of its own, last, while something uses them.
    expect(v[v.length - 1]).toBe("inUse");
    expect(chooseView(v, "inUse")).toBe("inUse");
    expect(
      chooseView(availableViews({ ...none, approval: true, inUse: true }), "inUse"),
    ).toBe("approval");
    expect(
      chooseView(availableViews({ ...none, question: true, inUse: true }), "inUse"),
    ).toBe("question");
    // Nothing in use any more: not an empty page, the first one.
    expect(availableViews({ ...none, media: true })).not.toContain("inUse");
    expect(chooseView(availableViews({ ...none, media: true }), "inUse")).toBe("media");
  });
  it("puts a call going on first, as a page among the others (never stuck on it)", () => {
    const v = availableViews({ ...none, media: true, call: true, inUse: true });
    expect(v).toEqual(["inUse", "media", "clock", "timer", "note", "system", "chat"]);
    // A click on the call opens its page…
    expect(chooseView(v, "inUse")).toBe("inUse");
    expect(chooseView(v, null)).toBe("inUse");
    // …with its dots under it, and every other page still reachable.
    expect(dotsUnder("inUse", v)).toBe(v.length);
    expect(stepView(v, "inUse", 1)).toBe("media");
    expect(chooseView(v, stepView(v, "inUse", 1))).toBe("media");
    expect(chooseView(v, "clock")).toBe("clock");
    expect(chooseView(v, "palette")).toBe("palette");
    // Paging back reaches the call again.
    expect(stepView(v, "media", -1)).toBe("inUse");
    // The phone waiting for an answer still comes before it.
    expect(availableViews({ ...none, call: true, phone: true }).slice(0, 2)).toEqual(["phone", "inUse"]);
    // With the user's pages hidden, the call stays.
    expect(
      availableViews({ ...none, call: true }, DEFAULT_PAGES.map((p) => ({ ...p, visible: false }))),
    ).toEqual(["inUse"]);
  });
  it("shows no dots only under views shown alone", () => {
    const v = availableViews({ ...none, media: true, inUse: true });
    expect(dotsUnder("media", v)).toBe(v.length);
    expect(dotsUnder("inUse", v)).toBe(v.length);
    for (const alone of ["palette", "arrived", "incoming", "shot", "voice"] as const)
      expect(dotsUnder(alone, v)).toBe(0);
  });
  it("shows a call ringing first, over everything, only while it rings", () => {
    const v = availableViews({ ...none, media: true });
    expect(chooseView(v, "incoming", { ringing: true })).toBe("incoming");
    expect(
      chooseView(availableViews({ ...none, approval: true }), "incoming", {
        ringing: true,
      }),
    ).toBe("incoming");
    // Not ringing anymore: the first page.
    expect(chooseView(v, "incoming")).toBe("media");
    expect(v).not.toContain("incoming");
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
    expect(
      availableViews({
        approval: false,
        agent: true,
        media: true,
        notice: true,
      })[0],
    ).toBe("notice");
    expect(
      availableViews({
        approval: true,
        agent: false,
        media: false,
        notice: true,
      }),
    ).toEqual(["approval"]);
  });

  it("the phone waiting for an answer comes first, but never over a permission request", () => {
    expect(
      availableViews({ ...none, media: true, notice: true, phone: true }).slice(
        0,
        3,
      ),
    ).toEqual(["phone", "notice", "media"]);
    expect(availableViews({ ...none, approval: true, phone: true })).toEqual([
      "approval",
    ]);
    expect(chooseView(availableViews({ ...none, phone: true }), null)).toBe(
      "phone",
    );
    expect(chooseView(availableViews(none), "phone")).toBe("clock");
  });

  it("back after a while away, what arrived comes first (after an update's news), never over a permission request", () => {
    expect(
      availableViews({ ...none, media: true, notice: true, back: true }).slice(
        0,
        3,
      ),
    ).toEqual(["back", "notice", "media"]);
    expect(
      availableViews({ ...none, whatsNew: true, back: true }).slice(0, 2),
    ).toEqual(["whatsNew", "back"]);
    expect(availableViews({ ...none, approval: true, back: true })).toEqual([
      "approval",
    ]);
  });
  it("the file that just arrived is shown while there is one, the list after", () => {
    const v = availableViews({ ...none, files: true });
    expect(chooseView(v, "fileArrived", { fileArrived: true })).toBe(
      "fileArrived",
    );
    // Cleared when the drop closed: the next tap opens the list, never an empty page.
    expect(chooseView(v, "fileArrived")).toBe("files");
    expect(
      chooseView(availableViews(none), "fileArrived", { fileArrived: true }),
    ).toBe("clock");
  });

  it("features switched off leave the drop; the clock, the timer and the note always stay", () => {
    expect(availableViews({ ...none, system: false, chat: false })).toEqual([
      "clock",
      "timer",
      "note",
    ]);
    expect(availableViews({ ...none, notifications: true })).toEqual([
      "notifications",
      "clock",
      "timer",
      "note",
      "system",
      "chat",
    ]);
  });

  it("follows the user's order and leaves hidden pages out", () => {
    const pages = (ids: [PageId, boolean][]): PageSetting[] =>
      ids.map(([id, visible]) => ({ id, visible }));
    const mine = pages([
      ["chat", true],
      ["media", true],
      ["clock", false],
      ["agent", true],
      ["system", false],
      ["notifications", true],
      ["integrations", true],
    ]);
    expect(availableViews({ ...none, media: true, agent: true }, mine)).toEqual(
      ["chat", "media", "agent"],
    );
    // Notes and permission requests still come first, whatever the order.
    expect(
      availableViews({ ...none, media: true, notice: true }, mine)[0],
    ).toBe("notice");
    expect(
      availableViews({ ...none, approval: true, media: true }, mine),
    ).toEqual(["approval"]);
    // Everything hidden or unavailable: the clock, so the panel is never empty.
    const allHidden = DEFAULT_PAGES.map((p) => ({ ...p, visible: false }));
    expect(availableViews({ ...none, media: true }, allHidden)).toEqual([
      "clock",
    ]);
    expect(availableViews({ ...none, notice: true }, allHidden)).toEqual([
      "notice",
    ]);
    // A hidden page asked for by name (the note's shortcut, the palette) is
    // there while it is the one asked for, in its place; the others stay out.
    const noNote = DEFAULT_PAGES.map((p) =>
      p.id === "note" || p.id === "timer" ? { ...p, visible: false } : p,
    );
    expect(availableViews(none, noNote)).toEqual(["clock", "system", "chat"]);
    expect(availableViews(none, noNote, "note")).toEqual([
      "clock",
      "note",
      "system",
      "chat",
    ]);
    expect(chooseView(availableViews(none, noNote, "note"), "note")).toBe(
      "note",
    );
    expect(
      availableViews({ ...none, media: true }, allHidden, "timer"),
    ).toEqual(["timer"]);
    // Asked for, but not there to show (no music): left out all the same.
    expect(availableViews(none, allHidden, "media")).toEqual(["clock"]);
  });
});

describe("what just arrived and what a click opens", () => {
  const v = availableViews({
    approval: false,
    agent: false,
    media: true,
    notifications: true,
  });

  it("a notification that just arrived shows alone while it is there; then the list", () => {
    expect(chooseView(v, "arrived", { arrived: true })).toBe("arrived");
    expect(chooseView(v, "arrived")).toBe("notifications");
    const without = availableViews({
      approval: false,
      agent: false,
      media: true,
    });
    expect(chooseView(without, "arrived")).toBe(without[0]);
    // A permission request still comes first.
    expect(
      chooseView(
        availableViews({ approval: true, agent: true, media: true }),
        "arrived",
        { arrived: true },
      ),
    ).toBe("approval");
  });

  it("a click opens the music while it plays (unless the user wants the first page)", () => {
    expect(tapChoice(null, true, "media")).toBe("media");
    expect(tapChoice("integrations", true, "media")).toBe("media");
    expect(tapChoice(null, false, "media")).toBeNull();
    expect(tapChoice("integrations", false, "media")).toBe("integrations");
    expect(tapChoice(null, true, "first")).toBeNull();
  });

  it("on the notch or the island, a click opens the note the pill shows, music or not", () => {
    expect(tapChoice(null, true, "media", "notice")).toBe("notice");
    expect(tapChoice("chat", true, "first", "notifications")).toBe(
      "notifications",
    );
    expect(tapChoice("media", false, "media", null)).toBe("media");
  });

  it("paging has a direction; an alert or the palette comes from the depth", () => {
    const ids = ["media", "clock", "timer", "note"];
    expect(pageDirection(ids, "media", "timer")).toBe("next");
    expect(pageDirection(ids, "note", "clock")).toBe("prev");
    expect(pageDirection(ids, "palette", "clock")).toBeNull();
    expect(pageDirection(ids, "clock", "notice")).toBeNull();
    expect(pageDirection(ids, "clock", "clock")).toBeNull();
    expect(pageDirection(undefined, "media", "clock")).toBeNull();
    expect(pageDirection(ids, undefined, "clock")).toBeNull();
  });
  it("a new capture shows alone while there is one", () => {
    const v = availableViews({
      approval: false,
      agent: false,
      media: false,
      files: true,
    });
    expect(chooseView(v, "shot", { shot: true })).toBe("shot");
    expect(chooseView(v, "shot")).toBe(v[0]);
    // A permission request still comes first.
    expect(
      chooseView(
        availableViews({ approval: true, agent: false, media: false }),
        "shot",
        { shot: true },
      ),
    ).toBe("approval");
  });
  it("the voice shows while it is going on, never over a permission request", () => {
    const v = availableViews({ approval: false, agent: false, media: true });
    expect(chooseView(v, "voice", { voice: true })).toBe("voice");
    expect(chooseView(v, "voice")).toBe(v[0]);
    expect(
      chooseView(
        availableViews({ approval: true, agent: false, media: false }),
        "voice",
        { voice: true },
      ),
    ).toBe("approval");
  });
});
