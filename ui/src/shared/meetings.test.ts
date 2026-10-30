import { describe, expect, it } from "vitest";
import { isLink, JOIN_BEFORE, joinable } from "./meetings";

describe("joining a meeting", () => {
  const now = 1_000_000_000;
  const call = { join: "meet" as const, start: now + 10 * 60_000, end: now + 70 * 60_000, allDay: false };
  it("is offered from a quarter of an hour before until the end", () => {
    expect(joinable(call, now)).toBe(true);
    expect(joinable({ ...call, start: now + JOIN_BEFORE + 1 }, now)).toBe(false);
    expect(joinable({ ...call, start: now - 30 * 60_000, end: now + 1 }, now)).toBe(true);
    expect(joinable({ ...call, end: now }, now)).toBe(false);
  });
  it("only for a video call, never all day", () => {
    expect(joinable({ ...call, join: undefined }, now)).toBe(false);
    expect(joinable({ ...call, allDay: true }, now)).toBe(false);
  });
  it("hides a place that is only the link", () => {
    expect(isLink("https://meet.google.com/abc-defg-hij")).toBe(true);
    expect(isLink("Sala 2")).toBe(false);
    expect(isLink("Sala 2 https://x")).toBe(false);
    expect(isLink(null)).toBe(false);
  });
});
