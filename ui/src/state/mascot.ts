// Astro, the little creature in the closed notch or island (Settings ›
// Personality): what it is doing now, from what happens. Pure rules (no DOM,
// no timers of their own: the caller passes `now`), so every one is tested;
// the store below keeps one timeout for the next change, never a loop.
//
//   idle ── no pokes for a few minutes (or a short while at night) ──▶ sleep
//   sleep ── a poke (the pointer near, something new) ──▶ stretch ──▶ idle
//   anything ── an agent done, a download, the timer ──▶ cheer ──▶ back
//   anything ── an agent failed ──▶ worried ──▶ back
//   idle ── music playing ──▶ music (bobs to the beat, never falls asleep)

import { createEffect, createSignal, onCleanup, untrack, type Accessor } from "solid-js";

export type MascotPose = "idle" | "sleep" | "stretch" | "cheer" | "worried" | "music" | "listening" | "speaking";

/** A pose that lasts a moment, then gives way to whatever comes next. */
export type Reaction = "stretch" | "cheer" | "worried";

export interface MascotState {
  /** The last sign of life (ms): the pointer near, something new. */
  lastPoke: number;
  reaction: { pose: Reaction; until: number } | null;
}

export interface MascotInput {
  /** Something is playing. */
  music: boolean;
  /** It is night (and it may sleep at night), or Modo Noche is on. */
  night: boolean;
}

export const MASCOT_TIMING = {
  /** Awake this long without a poke, then it dozes off. */
  sleepAfter: 4 * 60_000,
  /** At night it goes back to sleep much sooner. */
  nightNap: 45_000,
  stretch: 1_500,
  cheer: 2_600,
  worried: 4_200,
};

export const NIGHT = { from: 23, to: 7 };

export function start(now: number): MascotState {
  return { lastPoke: now, reaction: null };
}

/** What it is doing at `now`, and when that may change by itself (null: only
 *  when something happens). */
export function poseAt(s: MascotState, input: MascotInput, now: number): { pose: MascotPose; nextAt: number | null } {
  if (s.reaction && now < s.reaction.until) return { pose: s.reaction.pose, nextAt: s.reaction.until };
  if (input.music) return { pose: "music", nextAt: null };
  const dozeAt = s.lastPoke + (input.night ? MASCOT_TIMING.nightNap : MASCOT_TIMING.sleepAfter);
  if (now >= dozeAt) return { pose: "sleep", nextAt: null };
  return { pose: "idle", nextAt: dozeAt };
}

/** A sign of life: asleep, it wakes with a stretch. */
export function poke(s: MascotState, input: MascotInput, now: number): MascotState {
  const asleep = poseAt(s, input, now).pose === "sleep";
  if (asleep) return { lastPoke: now, reaction: { pose: "stretch", until: now + MASCOT_TIMING.stretch } };
  return { ...s, lastPoke: now };
}

/** Something to celebrate or to worry about: it wakes up for it. Worry does
 *  not cut a cheer short, a cheer does replace worry. */
export function react(s: MascotState, kind: "cheer" | "worried", now: number): MascotState {
  const live = s.reaction && now < s.reaction.until ? s.reaction : null;
  if (kind === "worried" && live?.pose === "cheer") return { ...s, lastPoke: now };
  return { lastPoke: now, reaction: { pose: kind, until: now + MASCOT_TIMING[kind] } };
}

/** Night is from 23:00 to 7:00, local time. */
export function isNight(d: Date): boolean {
  const h = d.getHours();
  return h >= NIGHT.from || h < NIGHT.to;
}

/** When night starts or ends next (ms), after `d`. */
export function nextNightChange(d: Date): number {
  const n = new Date(d);
  n.setMinutes(0, 0, 0);
  const h = d.getHours();
  if (h >= NIGHT.from) {
    n.setDate(n.getDate() + 1);
    n.setHours(NIGHT.to);
  } else if (h < NIGHT.to) n.setHours(NIGHT.to);
  else n.setHours(NIGHT.from);
  return n.getTime();
}

/** Where it looks (-1 left … 1 right, in halves) with the pointer at `x` and
 *  the island's centre at `cx`: a coarse value, so moving the mouse redraws
 *  it a handful of times, not on every event. */
export function lookAt(x: number, cx: number): number {
  const v = Math.max(-1, Math.min(1, (x - cx) / 240));
  return Math.round(v * 2) / 2 || 0;
}

/** From the browser preview (`?mascot=idle|sleep|cheer|music|worried|stretch`). */
export function previewPose(name: string | null): MascotPose | null {
  return name && ["idle", "sleep", "stretch", "cheer", "worried", "music", "listening", "speaking"].includes(name) ? (name as MascotPose) : null;
}

export interface MascotStore {
  pose: Accessor<MascotPose>;
  /** A sign of life (the pointer near the island, the panel opened). */
  poke(): void;
  cheer(): void;
  worried(): void;
}

export interface MascotLive {
  music: boolean;
  /** "Dormir de noche": it may sleep from 23:00 to 7:00. */
  sleepAtNight: boolean;
  /** Modo Noche is on: night all day. */
  nightMode: boolean;
}

/** `live` is read reactively (music, the settings); `pinned` (the preview)
 *  keeps one pose. One timeout for the next change and one for the next
 *  dusk or dawn: nothing ticks in between. */
export function createMascotStore(live: () => MascotLive, pinned: MascotPose | null = null): MascotStore {
  let state = start(Date.now());
  const [pose, setPose] = createSignal<MascotPose>(pinned ?? "idle");
  const [dark, setDark] = createSignal(isNight(new Date()));
  let clock = 0;
  const watchClock = () => {
    const now = new Date();
    setDark(isNight(now));
    clock = window.setTimeout(watchClock, Math.max(1_000, nextNightChange(now) - now.getTime() + 1_000));
  };
  watchClock();
  const input = (): MascotInput => {
    const l = live();
    return { music: l.music, night: l.nightMode || (l.sleepAtNight && dark()) };
  };
  let timer = 0;
  const settle = () => {
    window.clearTimeout(timer);
    if (pinned) return;
    const now = Date.now();
    const p = poseAt(state, input(), now);
    setPose(p.pose);
    if (p.nextAt !== null) timer = window.setTimeout(settle, Math.max(50, p.nextAt - now + 20));
  };
  // Music, night or the settings changed: look again.
  createEffect(settle);
  onCleanup(() => {
    window.clearTimeout(timer);
    window.clearTimeout(clock);
  });
  const at = (f: (s: MascotState, now: number) => MascotState) => {
    state = f(state, Date.now());
    untrack(settle);
  };
  return {
    pose,
    poke: () => at((s, now) => poke(s, untrack(input), now)),
    cheer: () => at((s, now) => react(s, "cheer", now)),
    worried: () => at((s, now) => react(s, "worried", now)),
  };
}
