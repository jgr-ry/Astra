import { describe, expect, it } from "vitest";
import type { CallNote, WinNotification } from "../shared/bridge";
import { callIn } from "./notifications";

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
