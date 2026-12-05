import { describe, expect, it } from "vitest";
import type { WinNotification } from "../../shared/bridge";
import { codeGroups, FOLDED, groups, initialOf, listHeight, tileColour } from "./notificationGroups";

const n = (id: number, appId: string): WinNotification => ({ id, appId, app: appId, title: `t${id}`, body: "", createdAtMs: id });

describe("the notifications list", () => {
  it("groups by app, the app with the newest first, wherever its others are", () => {
    const g = groups([n(5, "WhatsApp"), n(4, "Outlook"), n(3, "WhatsApp"), n(2, "Teams"), n(1, "Outlook")]);
    expect(g.map((x) => x.appId)).toEqual(["WhatsApp", "Outlook", "Teams"]);
    expect(g[0].items.map((x) => x.id)).toEqual([5, 3]);
    expect(g[1].items.map((x) => x.id)).toEqual([4, 1]);
  });

  it("grows with what it shows, folded groups count only their first ones, and stops at a cap", () => {
    const one = groups([n(1, "A")]);
    const many = groups([1, 2, 3, 4, 5].map((i) => n(i, "A")));
    const folded = listHeight(many, () => false);
    const open = listHeight(many, () => true);
    expect(listHeight(one, () => false)).toBeLessThan(folded);
    expect(open).toBeGreaterThan(folded);
    expect(FOLDED).toBe(2);
    const huge = groups(Array.from({ length: 40 }, (_, i) => n(i, `app${i}`)));
    expect(listHeight(huge, () => true)).toBe(440);
  });
});

describe("an app without a logo", () => {
  it("shows its initial on a colour of its own", () => {
    expect(initialOf("Microsoft Teams")).toBe("M");
    expect(initialOf("7-Zip")).toBe("7");
    expect(initialOf("¡Óscar!")).toBe("Ó");
    expect(initialOf("  ")).toBe("?");
    expect(tileColour("WhatsApp")).toBe(tileColour("whatsapp"));
    expect(tileColour("WhatsApp")).toMatch(/^#[0-9a-f]{6}$/);
  });
});

describe("one-time codes", () => {
  it("are shown in halves to read them by", () => {
    expect(codeGroups("482913")).toEqual(["482", "913"]);
    expect(codeGroups("12345678")).toEqual(["1234", "5678"]);
    expect(codeGroups("7Y2KQ9")).toEqual(["7Y2", "KQ9"]);
    expect(codeGroups("4821")).toEqual(["4821"]);
    expect(codeGroups("51936")).toEqual(["51936"]);
    // Together again they are the code itself (what Rust copies).
    expect(codeGroups("82736154").join("")).toBe("82736154");
  });
});

import { plainSummary, replyAppOf } from "./notificationGroups";

describe("the AI on notifications", () => {
  it("answers WhatsApp and Discord only", () => {
    expect(replyAppOf({ appId: "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", app: "WhatsApp" })).toBe("whatsapp");
    expect(replyAppOf({ appId: "com.squirrel.Discord.Discord", app: "Discord" })).toBe("discord");
    expect(replyAppOf({ appId: "Outlook", app: "Outlook" })).toBeNull();
  });
  it("shows the summary as plain lines", () => {
    expect(plainSummary("**Marta** pregunta algo\n- 3 correos\n## CI")).toBe("Marta pregunta algo\n· 3 correos\nCI");
  });
});
