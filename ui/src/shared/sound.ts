// ASTRA's alert sounds, synthesised with Web Audio: no recorded files.
// Each cue is a few struck notes. A note is a handful of sine partials with
// the overtone ratios of a real object — a glass, a wooden bar, a small bell —
// each fading at its own pace, plus a tiny filtered click for the strike.
// Short, soft and quiet by default. The user may give an event a sound of
// their own (Settings › Sounds): a short file, decoded once and played the
// same way, at the same volume.

export type Cue = "attention" | "finished" | "error" | "notice" | "notification" | "success" | "message" | "action" | "drop" | "timer";

/** What the note is struck on: overtone ratio, loudness and how long it rings (× the note's length). */
type Timbre = [ratio: number, amp: number, ring: number][];

const GLASS: Timbre = [
  [1, 1, 1],
  [2.32, 0.32, 0.55],
  [4.25, 0.14, 0.3],
];
// A marimba-like bar: the strong 4th and 10th partials of a tuned bar.
const WOOD: Timbre = [
  [1, 1, 1],
  [3.93, 0.22, 0.28],
  [9.2, 0.06, 0.12],
];
const BELL: Timbre = [
  [1, 1, 1],
  [2.76, 0.36, 0.5],
  [5.4, 0.16, 0.3],
  [8.93, 0.07, 0.18],
];

interface Note {
  /** Hz. */
  f: number;
  /** Start, seconds after the cue begins. */
  at: number;
  /** How long it rings, seconds. */
  len: number;
  timbre: Timbre;
  /** Relative loudness 0–1. */
  gain?: number;
  /** Starts this much lower and slides up within 30 ms: a soft "pop". */
  pop?: number;
}

const CUES: Record<Cue, Note[]> = {
  // Something needs you (a permission, a question): two wooden notes, rising.
  attention: [
    { f: 784, at: 0, len: 0.42, timbre: WOOD },
    { f: 1046.5, at: 0.13, len: 0.6, timbre: WOOD },
  ],
  // An agent finished: a small glass arpeggio going up.
  finished: [
    { f: 1046.5, at: 0, len: 0.5, timbre: GLASS, gain: 0.7 },
    { f: 1318.5, at: 0.075, len: 0.55, timbre: GLASS, gain: 0.65 },
    { f: 1568, at: 0.15, len: 0.8, timbre: GLASS, gain: 0.7 },
  ],
  // Something failed: two low, muted knocks going down.
  error: [
    { f: 370, at: 0, len: 0.22, timbre: WOOD, gain: 0.9 },
    { f: 293.7, at: 0.12, len: 0.32, timbre: WOOD },
  ],
  // A note from an automation: one soft pop.
  notice: [{ f: 1175, at: 0, len: 0.45, timbre: GLASS, gain: 0.75, pop: 0.7 }],
  // A Windows notification: a light tap on a glass.
  notification: [{ f: 1568, at: 0, len: 0.32, timbre: GLASS, gain: 0.5 }],
  // A payment, a deploy that went well: a bright bell pair.
  success: [
    { f: 1568, at: 0, len: 0.5, timbre: BELL, gain: 0.55 },
    { f: 2093, at: 0.085, len: 0.75, timbre: BELL, gain: 0.5 },
  ],
  // The chat's answer is ready (and you were not looking): two glass notes, a fourth apart.
  message: [
    { f: 784, at: 0, len: 0.38, timbre: GLASS, gain: 0.6 },
    { f: 1046.5, at: 0.09, len: 0.62, timbre: GLASS, gain: 0.55 },
  ],
  // Something the chat did on the computer is done: one short, light tick.
  action: [{ f: 1318.5, at: 0, len: 0.2, timbre: WOOD, gain: 0.5 }],
  // The timer is done: a small bell rung three times, falling — clear enough
  // to hear from across the room, still soft.
  timer: [
    { f: 1568, at: 0, len: 0.7, timbre: BELL, gain: 0.6 },
    { f: 1318.5, at: 0.28, len: 0.7, timbre: BELL, gain: 0.55 },
    { f: 1046.5, at: 0.56, len: 1.1, timbre: BELL, gain: 0.6 },
  ],
  // Files landed in the chat: a soft pop that settles.
  drop: [
    { f: 622, at: 0, len: 0.26, timbre: WOOD, gain: 0.8, pop: 0.72 },
    { f: 932, at: 0.055, len: 0.3, timbre: GLASS, gain: 0.32 },
  ],
};

/** The audio device is let go this long after the last sound ends. */
const REST_AFTER_MS = 4000;

export class Sounds {
  private ctx: AudioContext | null = null;
  /** Letting the device go after the last sound (see `rest`). */
  private restTimer: ReturnType<typeof setTimeout> | undefined;
  private resting = false;
  private noise: AudioBuffer | null = null;
  private last = new Map<Cue | string, number>();
  /** The user's own sounds, decoded once (by the file's kept name). */
  private files = new Map<string, Promise<AudioBuffer | null>>();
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
      const ctx = this.wake();
      // A gentle low-pass takes the edge off the highest partials.
      const soften = ctx.createBiquadFilter();
      soften.type = "lowpass";
      soften.frequency.value = 9000;
      const master = ctx.createGain();
      // Perceived loudness is roughly logarithmic: square the slider.
      master.gain.value = 0.2 * (this.volume / 100) ** 2;
      soften.connect(master);
      master.connect(ctx.destination);
      const t0 = ctx.currentTime + 0.01;
      for (const n of CUES[cue]) this.strike(ctx, soften, t0 + n.at, n);
      this.rest(Math.max(...CUES[cue].map((n) => n.at + n.len)));
    } catch {
      // No audio device, or audio blocked: silence is fine.
    }
  }

  /** Plays one of the user's own sounds (`key`: its kept name; `load`
   *  gives its bytes). False when it cannot be played: the caller falls back
   *  to ASTRA's own. At most ten seconds. */
  async playFile(key: string, load: () => Promise<{ data: string } | null>): Promise<boolean> {
    if (!this.enabled || this.volume <= 0 || typeof AudioContext === "undefined") return true;
    const now = performance.now();
    if (now - (this.last.get(key) ?? -Infinity) < 1000) return true;
    this.last.set(key, now);
    try {
      const ctx = this.wake();
      let buffer = this.files.get(key);
      if (!buffer) {
        buffer = load().then((f) => (f ? ctx.decodeAudioData(bytesOf(f.data).buffer as ArrayBuffer) : null)).catch(() => null);
        if (this.files.size > 24) this.files.clear();
        this.files.set(key, buffer);
      }
      const decoded = await buffer;
      if (!decoded) {
        this.files.delete(key);
        return false;
      }
      const src = ctx.createBufferSource();
      src.buffer = decoded;
      const g = ctx.createGain();
      // A recorded sound is louder than the struck notes: the same curve, less gain.
      g.gain.value = 0.6 * (this.volume / 100) ** 2;
      src.connect(g);
      g.connect(ctx.destination);
      const t0 = ctx.currentTime + 0.01;
      src.start(t0);
      src.stop(t0 + Math.min(10, decoded.duration));
      this.rest(Math.min(10, decoded.duration));
      return true;
    } catch {
      return false;
    }
  }

  /** The context, running (created the first time). */
  private wake(): AudioContext {
    this.ctx ??= new AudioContext();
    const ctx = this.ctx;
    clearTimeout(this.restTimer);
    // Also while a suspend is still on its way: the resume comes after it.
    if (ctx.state === "suspended" || this.resting) void ctx.resume();
    this.resting = false;
    return ctx;
  }

  /** A running AudioContext keeps the audio output open (WebView2's audio
   *  process and a thread rendering silence): a few seconds after the last
   *  sound (`seconds` long) it is suspended; the next sound resumes it. */
  private rest(seconds: number): void {
    clearTimeout(this.restTimer);
    this.restTimer = setTimeout(() => {
      const ctx = this.ctx;
      if (!ctx || ctx.state !== "running") return;
      this.resting = true;
      void ctx.suspend().catch(() => undefined);
    }, seconds * 1000 + REST_AFTER_MS);
  }

  /** Forgets a decoded file (it was replaced or removed). */
  forget(key: string): void {
    this.files.delete(key);
  }

  private strike(ctx: AudioContext, out: AudioNode, start: number, n: Note): void {
    const peak = n.gain ?? 1;
    const end = start + n.len;
    for (const [ratio, amp, ring] of n.timbre) {
      const f = n.f * ratio;
      if (f > 16000) continue;
      const osc = ctx.createOscillator();
      const g = ctx.createGain();
      osc.type = "sine";
      if (n.pop) {
        osc.frequency.setValueAtTime(f * n.pop, start);
        osc.frequency.exponentialRampToValueAtTime(f, start + 0.03);
      } else {
        osc.frequency.value = f;
      }
      const stop = start + Math.max(0.05, n.len * ring);
      g.gain.setValueAtTime(0.0001, start);
      g.gain.exponentialRampToValueAtTime(peak * amp, start + 0.004);
      g.gain.exponentialRampToValueAtTime(0.0001, stop);
      osc.connect(g);
      g.connect(out);
      osc.start(start);
      osc.stop(stop + 0.02);
    }
    // The strike: 12 ms of noise, band-passed around the note's upper partials.
    this.noise ??= whiteNoise(ctx);
    const click = ctx.createBufferSource();
    click.buffer = this.noise;
    const band = ctx.createBiquadFilter();
    band.type = "bandpass";
    band.frequency.value = Math.min(12000, n.f * 3);
    band.Q.value = 1.2;
    const cg = ctx.createGain();
    cg.gain.setValueAtTime(0.12 * peak, start);
    cg.gain.exponentialRampToValueAtTime(0.0001, start + 0.012);
    click.connect(band);
    band.connect(cg);
    cg.connect(out);
    click.start(start);
    click.stop(Math.min(end, start + 0.03));
  }
}

/** Base64 to bytes. */
function bytesOf(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function whiteNoise(ctx: AudioContext): AudioBuffer {
  const buf = ctx.createBuffer(1, Math.ceil(ctx.sampleRate * 0.03), ctx.sampleRate);
  const data = buf.getChannelData(0);
  for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
  return buf;
}
