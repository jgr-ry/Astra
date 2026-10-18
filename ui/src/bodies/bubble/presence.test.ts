import { describe, expect, it } from "vitest";
import { PRESENCE_TIMING as T, PresenceMachine } from "./presence";

const far = { proximity: Infinity, inside: false };
const near = { proximity: 0.6, inside: false };
const over = { proximity: 0.1, inside: true };

describe("PresenceMachine", () => {
  it("hidden → peek → hover as the pointer reaches the top edge", () => {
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

  it("tap opens, a second tap closes", () => {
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
    m.update(far, 100);
    expect(m.state).toBe("expanded");
    m.tick(far, 100 + T.collapseAfter - 1);
    expect(m.state).toBe("expanded");
    m.tick(far, 100 + T.collapseAfter + 1);
    expect(m.state).toBe("hidden");
  });

  it("a pinned panel (an approval) does not collapse on its own or on an outside press", () => {
    const m = new PresenceMachine();
    m.reveal(0);
    m.pinned = true;
    m.tick(far, T.collapseAfter * 10);
    m.outsidePress(T.collapseAfter * 10, far);
    expect(m.state).toBe("expanded");
    m.pinned = false;
    m.close(T.collapseAfter * 11, far);
    expect(m.state).toBe("hidden");
  });

  it("an outside press collapses; near the edge it lingers as a peek", () => {
    const m = new PresenceMachine();
    m.reveal(0);
    m.outsidePress(10, near);
    expect(m.state).toBe("peek");
    m.update(far, 10 + T.lingerAfterCollapse - 1);
    expect(m.state).toBe("peek");
    m.update(far, 10 + T.lingerAfterCollapse + 1);
    expect(m.state).toBe("hidden");
  });

  it("reports transitions", () => {
    const m = new PresenceMachine();
    const seen: string[] = [];
    m.onChange = (a, b) => seen.push(`${a}>${b}`);
    m.update(near, 0);
    m.update(over, 1);
    expect(seen).toEqual(["hidden>peek", "peek>hover"]);
  });

  it("a panel being typed into stays open with the pointer away, but closes on an outside press", () => {
    const m = new PresenceMachine();
    m.stay = true;
    m.reveal(0);
    m.update({ proximity: Infinity, inside: false }, 100);
    m.update({ proximity: Infinity, inside: false }, 60_000);
    expect(m.expanded).toBe(true);
    m.outsidePress(60_100, { proximity: Infinity, inside: false });
    expect(m.expanded).toBe(false);
  });

  it("even a panel that asks to stay closes once the pointer has been away for minutes (the user left by keyboard)", () => {
    const m = new PresenceMachine();
    m.stay = true;
    m.reveal(0); // away since 0
    m.update(far, 100);
    m.update(far, T.stayAtMost - 1);
    expect(m.expanded).toBe(true);
    m.update(far, T.stayAtMost);
    expect(m.expanded).toBe(false);
    // Coming back on it starts the count over.
    m.reveal(0);
    m.update(far, 1);
    m.update(over, T.stayAtMost - 10);
    m.update(far, T.stayAtMost + 10);
    m.update(far, T.stayAtMost * 2 - 10);
    expect(m.expanded).toBe(true);
    // Pinned (an approval): never on a timer.
    m.pinned = true;
    m.update(far, T.stayAtMost * 10);
    expect(m.expanded).toBe(true);
  });

  it("revealing an open panel keeps it as it is (the pointer may be on it)", () => {
    const m = new PresenceMachine();
    m.update(over, 0);
    m.tap(1, over);
    expect(m.state).toBe("interactive");
    m.reveal(2);
    expect(m.state).toBe("interactive");
  });

  it("when a hold ends, the away time starts again instead of collapsing at once", () => {
    const m = new PresenceMachine();
    m.reveal(0);
    m.pinned = true;
    m.tick(far, 10);
    m.tick(far, T.collapseAfter * 5);
    expect(m.state).toBe("expanded");
    // Answered in the terminal: the next content gets the full time.
    m.pinned = false;
    m.tick(far, T.collapseAfter * 5 + 1);
    expect(m.state).toBe("expanded");
    m.tick(far, T.collapseAfter * 6 + 2);
    expect(m.state).toBe("hidden");
    // The same for typing (stay).
    m.reveal(0);
    m.stay = true;
    m.tick(far, 1);
    m.tick(far, T.collapseAfter * 3);
    m.stay = false;
    m.tick(far, T.collapseAfter * 3 + 1);
    expect(m.state).toBe("expanded");
  });
});
