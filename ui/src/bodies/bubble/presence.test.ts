import { describe, expect, it } from "vitest";
import { PRESENCE_TIMING as T, PresenceMachine } from "./presence";

const far = { proximity: Infinity, inside: false };
const near = { proximity: 0.6, inside: false };
const over = { proximity: 0.1, inside: true };

describe("PresenceMachine", () => {
  it("hidden → peek → hover as the cursor approaches", () => {
    const m = new PresenceMachine();
    m.update(near, 0);
    expect(m.state).toBe("peek");
    m.update(over, 10);
    expect(m.state).toBe("hover");
  });

  it("has hysteresis so it does not flicker at the edge of the zone", () => {
    const m = new PresenceMachine();
    m.update({ proximity: 0.99, inside: false }, 0);
    expect(m.state).toBe("peek");
    m.update({ proximity: 1.1, inside: false }, 10);
    expect(m.state).toBe("peek");
    m.update({ proximity: 1.3, inside: false }, 20);
    expect(m.state).toBe("hidden");
  });

  it("tap expands, a second tap collapses", () => {
    const m = new PresenceMachine();
    m.update(over, 0);
    m.tap(1, over);
    expect(m.state).toBe("interactive");
    m.tap(2, over);
    expect(m.state).toBe("hover");
  });

  it("auto-collapses only after the pointer has been away long enough", () => {
    const m = new PresenceMachine();
    m.update(over, 0);
    m.tap(0, over);
    m.update(near, 100); // leaves the card
    expect(m.state).toBe("expanded");
    m.tick(near, 100 + T.collapseAfter - 1);
    expect(m.state).toBe("expanded");
    m.tick(near, 100 + T.collapseAfter + 1);
    expect(m.state).toBe("peek");
  });

  it("coming back cancels the auto-collapse", () => {
    const m = new PresenceMachine();
    m.update(over, 0);
    m.tap(0, over);
    m.update(near, 100);
    m.update(over, 1000);
    expect(m.state).toBe("interactive");
    m.tick(over, 100 + T.collapseAfter * 3);
    expect(m.state).toBe("interactive");
  });

  it("an outside press collapses; it lingers instead of vanishing at once", () => {
    const m = new PresenceMachine();
    m.reveal(0);
    m.outsidePress(10, far);
    expect(m.state).toBe("peek");
    m.update(far, 10 + T.lingerAfterCollapse - 1);
    expect(m.state).toBe("peek");
    m.update(far, 10 + T.lingerAfterCollapse + 1);
    expect(m.state).toBe("hidden");
  });

  it("drag ends in hover when the pointer is still on it", () => {
    const m = new PresenceMachine();
    m.update(over, 0);
    m.dragStart();
    m.update(far, 5); // ignored while dragging
    expect(m.state).toBe("dragging");
    m.dragEnd(10, over);
    expect(m.state).toBe("hover");
  });

  it("reports transitions", () => {
    const m = new PresenceMachine();
    const seen: string[] = [];
    m.onChange = (a, b) => seen.push(`${a}>${b}`);
    m.update(near, 0);
    m.update(over, 1);
    expect(seen).toEqual(["hidden>peek", "peek>hover"]);
  });
});
