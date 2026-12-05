import { describe, expect, it } from "vitest";
import type { CallNote, WinNotification } from "../shared/bridge";
import { callIn, mergeIcons } from "./notifications";

const n = (id: number, title: string, body: string): WinNotification => ({ id, appId: "WA", app: "WhatsApp", title, body, createdAtMs: id });
const note = (ringing: boolean, who: string, news = true): CallNote => ({ ringing, who, video: false, news });

describe("calls among the notifications", () => {
  // Newest first, as Rust sends them.
  const items = [n(4, "Marta", "Hola"), n(3, "Marta", "Llamada de voz entrante"), n(2, "Pare", "Llamada perdida"), n(1, "Mamá", "Llamada perdida")];
  const calls = { "3": note(true, "Marta"), "2": note(false, "Pare"), "1": note(false, "Mamá", false) };

  it("finds the newest call ringing and the newest one missed", () => {
    expect(callIn(items, calls, (c) => c.ringing)).toEqual({ id: 3, appId: "WA", app: "WhatsApp", who: "Marta", video: false });
    expect(callIn(items, calls, (c) => !c.ringing)?.id).toBe(2);
  });

  it("leaves out what was already there and what the user saw to", () => {
    const seen = new Set([2]);
    expect(callIn(items, calls, (c, id) => !c.ringing && c.news && !seen.has(id))).toBeNull();
    expect(callIn([n(5, "x", "y")], {}, () => true)).toBeNull();
  });
});

import { parcelNow } from "./notifications";

describe("parcels in the island", () => {
  const at = new Date(2026, 11, 5, 12, 0).getTime();
  const p = (id: number, minutesAgo: number): WinNotification => ({ id, appId: "Amazon", app: "Amazon", title: "t", body: "b", createdAtMs: at - minutesAgo * 60_000 });
  it("shows today's news, a delivery for two hours, never a parcel only shipped", () => {
    const items = [p(3, 5), p(2, 30), p(1, 60)];
    expect(parcelNow(items, { "3": { carrier: "amazon", status: "shipped" }, "2": { carrier: "correos", status: "out" } }, at)?.n.id).toBe(2);
    expect(parcelNow([p(1, 100)], { "1": { carrier: "amazon", status: "delivered" } }, at)?.parcel.status).toBe("delivered");
    expect(parcelNow([p(1, 150)], { "1": { carrier: "amazon", status: "delivered" } }, at)).toBeNull();
    // Out for delivery yesterday: over.
    expect(parcelNow([p(1, 13 * 60)], { "1": { carrier: "seur", status: "out" } }, at)).toBeNull();
    expect(parcelNow([p(1, 5)], {}, at)).toBeNull();
  });
});

describe("apps' logos", () => {
  it("takes a better logo that came later and drops one taken back", () => {
    const known = { Discord: "data:image/png;base64,generic", Chrome: "data:image/png;base64,generic", WA: "data:image/png;base64,wa" };
    const next = mergeIcons(known, { Discord: "data:image/png;base64,discord", Chrome: "" });
    expect(next).toEqual({ Discord: "data:image/png;base64,discord", WA: "data:image/png;base64,wa" });
    // The old map is left as it was (a signal's value).
    expect(known.Chrome).toBe("data:image/png;base64,generic");
  });
});
