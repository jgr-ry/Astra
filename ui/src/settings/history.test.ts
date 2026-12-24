import { describe, expect, it } from "vitest";
import { emptyTrail, step, visit } from "./history";

const at = (page: string, scroll = 0) => ({ page, scroll });

describe("Settings' back and forward", () => {
  it("goes back to where you were, and forward again to where you left", () => {
    let trail = visit(emptyTrail<string>(), at("home", 40));
    trail = visit(trail, at("drop", 300));
    const back = step(trail, at("sounds", 15), "back")!;
    expect(back.to).toEqual(at("drop", 300));
    const more = step(back.trail, at("drop", 300), "back")!;
    expect(more.to).toEqual(at("home", 40));
    expect(step(more.trail, at("home"), "back")).toBeNull();
    const ahead = step(more.trail, at("home", 40), "forward")!;
    expect(ahead.to).toEqual(at("drop", 300));
    expect(step(ahead.trail, at("drop"), "forward")!.to).toEqual(at("sounds", 15));
  });

  it("forgets what was ahead once you go somewhere new", () => {
    const back = step(visit(emptyTrail<string>(), at("home")), at("drop"), "back")!;
    expect(back.trail.future).toHaveLength(1);
    expect(step(visit(back.trail, at("home")), at("ai"), "forward")).toBeNull();
  });

  it("keeps a bounded number of places", () => {
    let trail = emptyTrail<string>();
    for (let i = 0; i < 100; i++) trail = visit(trail, at(String(i)));
    expect(trail.past.length).toBe(30);
    expect(trail.past.at(-1)!.page).toBe("99");
  });
});
