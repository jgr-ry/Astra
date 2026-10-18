// One requestAnimationFrame loop per window that stops itself when nothing moves:
// an idle ASTRA draws no frames at all.

type Tick = (dt: number, now: number) => boolean; // true = still busy

export class FrameLoop {
  private ticks = new Set<Tick>();
  private running = false;
  private last = 0;

  add(tick: Tick): () => void {
    this.ticks.add(tick);
    this.request();
    return () => this.ticks.delete(tick);
  }

  /** Something changed: make sure at least one more frame runs. */
  request(): void {
    if (this.running || typeof requestAnimationFrame === "undefined") return;
    this.running = true;
    // The first frame after a pause moves by one frame's time: the frame's own
    // timestamp can be earlier than now, and a zero step stutters the start.
    this.last = -1;
    requestAnimationFrame(this.frame);
  }

  private frame = (now: number) => {
    const dt = this.last < 0 ? 1 / 60 : Math.min(0.05, Math.max(0, (now - this.last) / 1000));
    this.last = now;
    let busy = false;
    // A tick that throws must not stop the loop for good (`running` would stay
    // true and no frame would ever run again: a drop frozen mid-shape).
    for (const tick of this.ticks) {
      try {
        busy = tick(dt, now) || busy;
      } catch (err) {
        console.error("[astra] frame tick failed", err);
      }
    }
    if (busy) requestAnimationFrame(this.frame);
    else this.running = false;
  };
}

export const frames = new FrameLoop();
