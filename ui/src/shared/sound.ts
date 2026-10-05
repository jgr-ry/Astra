// ASTRA's alert sounds: short tones synthesised with Web Audio — no recorded
// files (and none of Coucou's, whose sounds are not ours to use). Soft glass
// chimes with a fast attack and an exponential tail, quiet by default.

export type Cue = "attention" | "finished" | "error" | "notice" | "notification" | "success";

interface Note {
  /** Hz. */
  f: number;
  /** Start, seconds after the cue begins. */
  at: number;
  /** Length of the tail, seconds. */
  len: number;
  /** Relative loudness 0–1. */
  gain?: number;
}

const CUES: Record<Cue, Note[]> = {
  // Two rising notes: something needs you (permission, question).
  attention: [
    { f: 659.25, at: 0, len: 0.32 },
    { f: 880, at: 0.11, len: 0.42 },
  ],
  // A warm descending pair: done.
  finished: [
    { f: 1046.5, at: 0, len: 0.35, gain: 0.8 },
    { f: 783.99, at: 0.09, len: 0.5 },
  ],
  // Low and short: something failed.
  error: [
    { f: 392, at: 0, len: 0.22 },
    { f: 311.13, at: 0.12, len: 0.32 },
  ],
  // One soft drop of a note: a note from an automation.
  notice: [{ f: 987.77, at: 0, len: 0.38, gain: 0.8 }],
  // Lighter still: a Windows notification.
  notification: [{ f: 1174.66, at: 0, len: 0.28, gain: 0.6 }],
  // Bright pair: a payment, a deploy that went well.
  success: [
    { f: 1318.51, at: 0, len: 0.25, gain: 0.7 },
    { f: 1567.98, at: 0.07, len: 0.4, gain: 0.7 },
  ],
};

export class Sounds {
  private ctx: AudioContext | null = null;
  private last = new Map<Cue, number>();
  enabled = true;
  /** 0–100. */
  volume = 40;

  play(cue: Cue): void {
    if (!this.enabled || this.volume <= 0 || typeof AudioContext === "undefined") return;
    // The same cue twice within a second is one sound.
    const now = performance.now();
    if (now - (this.last.get(cue) ?? -Infinity) < 1000) return;
    this.last.set(cue, now);
    try {
      this.ctx ??= new AudioContext();
      const ctx = this.ctx;
      if (ctx.state === "suspended") void ctx.resume();
      const master = ctx.createGain();
      // Perceived loudness is roughly logarithmic: square the slider.
      master.gain.value = 0.22 * (this.volume / 100) ** 2;
      master.connect(ctx.destination);
      const t0 = ctx.currentTime + 0.01;
      for (const n of CUES[cue]) {
        const osc = ctx.createOscillator();
        const g = ctx.createGain();
        osc.type = "sine";
        osc.frequency.value = n.f;
        // A faint octave above gives the glassy edge.
        const over = ctx.createOscillator();
        const og = ctx.createGain();
        over.type = "sine";
        over.frequency.value = n.f * 2;
        og.gain.value = 0.18;
        const start = t0 + n.at;
        const peak = n.gain ?? 1;
        g.gain.setValueAtTime(0.0001, start);
        g.gain.exponentialRampToValueAtTime(peak, start + 0.008);
        g.gain.exponentialRampToValueAtTime(0.0001, start + n.len);
        osc.connect(g);
        over.connect(og);
        og.connect(g);
        g.connect(master);
        for (const o of [osc, over]) {
          o.start(start);
          o.stop(start + n.len + 0.02);
        }
      }
    } catch {
      // No audio device, or audio blocked: silence is fine.
    }
  }
}
