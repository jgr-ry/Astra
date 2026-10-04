// The Bubble's presence: hidden → peek → hover → expanded ⇄ interactive → collapse.
// Pure: no DOM, no Tauri, no timers of its own (the caller passes `now`), so every
// rule is unit-tested.

export type Presence = "hidden" | "peek" | "hover" | "dragging" | "expanded" | "interactive";

export interface PresenceInput {
  /** Cursor distance to the anchor in proximity radii (Infinity when far). */
  proximity: number;
  /** Cursor over the body's shape. */
  inside: boolean;
}

export const PRESENCE_TIMING = {
  /** Enter peek below this proximity, leave above `peekExit` (hysteresis). */
  peekEnter: 1.0,
  peekExit: 1.25,
  /** Expanded with the pointer away: collapse after this many ms. */
  collapseAfter: 2600,
  /** After a collapse, stay at hover/peek briefly instead of hiding at once. */
  lingerAfterCollapse: 900,
};

export class PresenceMachine {
  state: Presence = "hidden";
  private awaySince: number | null = null;
  private lingerUntil = 0;

  onChange: ((from: Presence, to: Presence) => void) | null = null;

  private go(next: Presence): void {
    if (next === this.state) return;
    const from = this.state;
    this.state = next;
    this.onChange?.(from, next);
  }

  get expanded(): boolean {
    return this.state === "expanded" || this.state === "interactive";
  }

  /** Cursor moved (or time passed): apply proximity / hover rules. */
  update(input: PresenceInput, now: number): void {
    const { proximity, inside } = input;
    switch (this.state) {
      case "hidden":
        if (inside) this.go("hover");
        else if (proximity < PRESENCE_TIMING.peekEnter) this.go("peek");
        break;
      case "peek":
        if (inside) this.go("hover");
        else if (proximity > PRESENCE_TIMING.peekExit && now >= this.lingerUntil) this.go("hidden");
        break;
      case "hover":
        if (!inside) this.go(proximity > PRESENCE_TIMING.peekExit && now >= this.lingerUntil ? "hidden" : "peek");
        break;
      case "dragging":
        break; // only drag events end a drag
      case "expanded":
        if (inside) {
          this.awaySince = null;
          this.go("interactive");
        } else if (this.awaySince === null) {
          this.awaySince = now;
        } else if (now - this.awaySince >= PRESENCE_TIMING.collapseAfter) {
          this.collapse(now, input);
        }
        break;
      case "interactive":
        if (!inside) {
          this.awaySince = now;
          this.go("expanded");
        }
        break;
    }
  }

  /** Time passing with no cursor change (auto-collapse, linger end). */
  tick(input: PresenceInput, now: number): void {
    this.update(input, now);
  }

  tap(now: number, input: PresenceInput): void {
    if (this.expanded) this.collapse(now, input);
    else {
      this.awaySince = input.inside ? null : now;
      this.go(input.inside ? "interactive" : "expanded");
    }
  }

  outsidePress(now: number, input: PresenceInput): void {
    if (this.expanded) this.collapse(now, input);
  }

  /** Tray "Show Bubble" or a second launch: open it where it is. */
  reveal(now: number): void {
    this.awaySince = now;
    this.go("expanded");
  }

  dragStart(): void {
    this.awaySince = null;
    this.go("dragging");
  }

  dragEnd(now: number, input: PresenceInput): void {
    if (this.state !== "dragging") return;
    this.lingerUntil = now + PRESENCE_TIMING.lingerAfterCollapse;
    this.go(input.inside ? "hover" : "peek");
  }

  private collapse(now: number, input: PresenceInput): void {
    this.awaySince = null;
    this.lingerUntil = now + PRESENCE_TIMING.lingerAfterCollapse;
    this.go(input.inside ? "hover" : "peek");
  }
}
