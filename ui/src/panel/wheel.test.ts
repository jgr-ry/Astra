import { describe, expect, it } from "vitest";
import { atEnd, GESTURE_GAP_MS, wheelMayPage, type WheelGesture } from "./wheel";

const list = (scrollTop: number, scrollHeight = 300, clientHeight = 150) => ({ scrollTop, scrollHeight, clientHeight });

describe("paging with the wheel over a list", () => {
  it("a list that does not scroll never keeps the wheel", () => {
    expect(atEnd(list(0, 150, 150), 1)).toBe(true);
    expect(atEnd(list(0, 151, 150), -1)).toBe(true);
  });

  it("scrolls the list first, then pages with a new gesture at its end", () => {
    const g: WheelGesture = { startedAtEnd: false, lastAt: -1e9 };
    // Scrolling down through the list.
    expect(wheelMayPage(g, 0, 0, 40, list(0))).toBe(false);
    expect(wheelMayPage(g, 50, 0, 40, list(100))).toBe(false);
    // Inertia runs into the end: still the same gesture, no page.
    expect(wheelMayPage(g, 100, 0, 40, list(150))).toBe(false);
    // A new turn of the wheel at the end pages.
    expect(wheelMayPage(g, 100 + GESTURE_GAP_MS + 1, 0, 40, list(150))).toBe(true);
  });

  it("at the top, scrolling up pages back; down scrolls the list", () => {
    const g: WheelGesture = { startedAtEnd: false, lastAt: -1e9 };
    expect(wheelMayPage(g, 0, 0, -40, list(0))).toBe(true);
    expect(wheelMayPage(g, 1000, 0, 40, list(0))).toBe(false);
  });

  it("a sideways swipe always pages, and so does the wheel away from any list", () => {
    const g: WheelGesture = { startedAtEnd: false, lastAt: -1e9 };
    expect(wheelMayPage(g, 0, 50, 5, list(70))).toBe(true);
    expect(wheelMayPage(g, 1000, 0, 40, null)).toBe(true);
  });

  it("a sideways swipe over a strip that scrolls sideways scrolls it first", () => {
    const row = (scrollLeft: number) => ({ scrollLeft, scrollWidth: 900, clientWidth: 400 });
    const g: WheelGesture = { startedAtEnd: false, lastAt: -1e9 };
    // Through the hours: the strip keeps it.
    expect(wheelMayPage(g, 0, 50, 0, list(0), row(0))).toBe(false);
    expect(wheelMayPage(g, 50, 50, 0, list(0), row(500))).toBe(false);
    // A new swipe at its end pages.
    expect(wheelMayPage(g, 50 + GESTURE_GAP_MS + 1, 50, 0, list(0), row(500))).toBe(true);
    // The wheel up and down over it is the page's, not the strip's.
    expect(wheelMayPage(g, 5000, 0, -40, null, row(200))).toBe(true);
  });
});
