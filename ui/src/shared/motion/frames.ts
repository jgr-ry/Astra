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
    this.last = performance.now();
    requestAnimationFrame(this.frame);
  }

  private frame = (now: number) => {
    const dt = Math.min(0.05, Math.max(0, (now - this.last) / 1000));
    this.last = now;
    let busy = false;
    for (const tick of this.ticks) busy = tick(dt, now) || busy;
    if (busy) requestAnimationFrame(this.frame);
    else this.running = false;
  };
}

export const frames = new FrameLoop();
