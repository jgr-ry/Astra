// The drop's presence: hidden → peek → hover → expanded ⇄ interactive → collapse.
// Pure: no DOM, no Tauri, no timers of its own (the caller passes `now`), so every
// rule is unit-tested.

export type Presence = "hidden" | "peek" | "hover" | "expanded" | "interactive";

export interface PresenceInput {
  /** Pointer depth below the top edge in approach zones (Infinity when away). */
  proximity: number;
  /** Pointer over the drawn body. */
  inside: boolean;
}

export const PRESENCE_TIMING = {
  /** Enter peek below this proximity, leave above `peekExit` (hysteresis). */
  peekEnter: 1.0,
  peekExit: 1.25,
  /** Open with the pointer away: collapse after this many ms (unless pinned). */
  collapseAfter: 4000,
  /** A view that asks to stay (typing, a chat with messages) still closes once
   * the pointer has been away this long: the user went elsewhere by keyboard
   * (Alt-Tab) and nothing would ever close it over the top of their screen. */
  stayAtMost: 180_000,
  /** After a collapse, stay out briefly instead of vanishing at once. */
  lingerAfterCollapse: 600,
};

export class PresenceMachine {
  state: Presence = "hidden";
  /** Open with the pointer away: closes after this many ms (Settings › Drop). */
  collapseAfter = PRESENCE_TIMING.collapseAfter;
  private awaySince: number | null = null;
  private lingerUntil = 0;
  private holdPinned = false;
  private holdStay = false;

  /** Something on the panel needs an answer (an approval): no auto-collapse. */
  get pinned(): boolean {
    return this.holdPinned;
  }
  set pinned(on: boolean) {
    if (this.holdPinned && !on) this.restartAway();
    this.holdPinned = on;
  }

  /** The user is typing (palette, chat): no closing on a timer; a click outside still closes. */
  get stay(): boolean {
    return this.holdStay;
  }
  set stay(on: boolean) {
    if (this.holdStay && !on) this.restartAway();
    this.holdStay = on;
  }

  /**
   * A hold just ended (the approval was answered in the terminal): the away
   * time counts from now, not from when the pointer left long ago — otherwise
   * whatever the panel shows next would vanish at once.
   */
  private restartAway(): void {
    if (this.awaySince !== null) this.awaySince = null;
  }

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

  /** Pointer moved (or time passed): apply proximity / hover rules. */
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
      case "expanded":
        if (inside) {
          this.awaySince = null;
          this.go("interactive");
        } else if (this.awaySince === null) {
          this.awaySince = now;
        } else if (!this.pinned && now - this.awaySince >= (this.stay ? PRESENCE_TIMING.stayAtMost : this.collapseAfter)) {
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
    if (this.expanded && !this.pinned) this.collapse(now, input);
  }

  /** Open on its own (an alert, the tray's "Show"). Already open: stays as it is. */
  reveal(now: number): void {
    if (this.expanded) return;
    this.awaySince = now;
    this.go("expanded");
  }

  /** Close from the content (a button, an answered alert). */
  close(now: number, input: PresenceInput): void {
    if (this.expanded) this.collapse(now, input);
  }

  private collapse(now: number, input: PresenceInput): void {
    this.awaySince = null;
    this.lingerUntil = now + PRESENCE_TIMING.lingerAfterCollapse;
    this.go(input.inside ? "hover" : input.proximity < PRESENCE_TIMING.peekExit ? "peek" : "hidden");
  }
}
