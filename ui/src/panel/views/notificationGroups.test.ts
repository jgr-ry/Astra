import { describe, expect, it } from "vitest";
import type { WinNotification } from "../../shared/bridge";
import { FOLDED, groups, listHeight } from "./notificationGroups";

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
