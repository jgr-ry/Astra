/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import en from "../../../locales/en-US.json";
import es from "../../../locales/es-ES.json";
import ca from "../../../locales/ca-ES.json";
import { describe, expect, it } from "vitest";
import { answerTo, IDLE_VOICE, nextVoice, VOICE_LEAVE_MS, voiceHolds, voiceLinger, waveBars } from "./voice";

describe("«Oye ASTRA» in the island", () => {
  it("goes from listening to what was done", () => {
    let s = nextVoice(IDLE_VOICE, { kind: "listening" });
    expect(s.phase).toBe("listening");
    expect(voiceLinger(s)).toBeNull();
    s = nextVoice(s, { kind: "thinking", heard: null });
    s = nextVoice(s, { kind: "thinking", heard: "pon música" });
    expect(s).toMatchObject({ phase: "thinking", heard: "pon música" });
    s = nextVoice(s, { kind: "done", what: "play", detail: "Bohemian Rhapsody" });
    expect(s).toMatchObject({ phase: "done", what: "play", heard: "pon música" });
    expect(voiceLinger(s)).toBeGreaterThan(1000);
  });

  it("a question waits for its answer and its reading before closing", () => {
    let s = nextVoice(IDLE_VOICE, { kind: "ask", question: "¿Qué tiempo hace?" });
    expect(s).toMatchObject({ phase: "answer", writing: true, heard: "¿Qué tiempo hace?" });
    expect(voiceLinger(s)).toBeNull();
    s = { ...s, writing: false, answer: "Sol." };
    s = nextVoice(s, { kind: "speaking", on: true });
    expect(voiceLinger(s)).toBeNull();
    s = nextVoice(s, { kind: "speaking", on: false });
    expect(voiceLinger(s)).toBeGreaterThan(3000);
    // A new phrase starts afresh.
    expect(nextVoice(s, { kind: "listening" })).toMatchObject({ phase: "listening", answer: "", heard: null });
  });

  it("does not close by itself while it listens, works, writes or reads", () => {
    const listening = nextVoice(IDLE_VOICE, { kind: "listening" });
    const thinking = nextVoice(listening, { kind: "thinking", heard: null });
    const asked = nextVoice(thinking, { kind: "ask", question: "¿Qué tiempo hace?" });
    for (const s of [listening, thinking, asked]) expect(voiceHolds(s), s.phase).toBe(true);
    const written = { ...asked, writing: false, answer: "Sol." };
    expect(voiceHolds(written)).toBe(false);
    expect(voiceHolds(nextVoice(written, { kind: "speaking", on: true }))).toBe(true);
    expect(voiceHolds(nextVoice(thinking, { kind: "done", what: "play", detail: null }))).toBe(false);
    expect(voiceHolds(IDLE_VOICE)).toBe(false);
  });

  it("the chat's answer to an earlier question is not taken for this one's", () => {
    const old = [
      { id: 1, role: "user" },
      { id: 2, role: "assistant" },
    ];
    expect(answerTo(old, 2)).toBeNull();
    expect(answerTo([...old, { id: 3, role: "user" }], 2)).toBeNull();
    const next = { id: 4, role: "assistant" };
    expect(answerTo([...old, { id: 3, role: "user" }, next], 2)).toBe(next);
    expect(answerTo([], 0)).toBeNull();
  });

  it("errors say why", () => {
    const s = nextVoice(IDLE_VOICE, { kind: "error", code: "noApp", detail: "Discordia" });
    expect(s).toMatchObject({ phase: "error", code: "noApp", detail: "Discordia" });
  });

  it("several apps wait to be tapped; «No te he entendido» stays long enough to read", () => {
    const apps = [
      { name: "Word", id: "w" },
      { name: "Excel", id: "e" },
    ];
    const s = nextVoice(nextVoice(IDLE_VOICE, { kind: "thinking", heard: "abre office" }), { kind: "choose", apps });
    expect(s).toMatchObject({ phase: "choose", choices: apps, heard: "abre office" });
    expect(voiceLinger(s)).toBeGreaterThan(10_000);
    // A new phrase forgets them.
    expect(nextVoice(s, { kind: "listening" })).toMatchObject({ phase: "listening", choices: [], confirm: null });
    const lost = nextVoice(IDLE_VOICE, { kind: "error", code: "notUnderstood", detail: null });
    expect(voiceLinger(lost)!).toBeGreaterThan(voiceLinger(nextVoice(IDLE_VOICE, { kind: "error", code: "noApp", detail: null }))!);
    // What the island does itself does not change the moment by itself.
    expect(nextVoice(s, { kind: "show", target: "palette", detail: "Spotify" })).toBe(s);
  });

  it("the time said aloud stays until it has been said", () => {
    let s = nextVoice(IDLE_VOICE, { kind: "done", what: "time", detail: "17:30" });
    s = nextVoice(s, { kind: "speaking", on: true });
    expect(voiceLinger(s)).toBeNull();
    s = nextVoice(s, { kind: "speaking", on: false });
    expect(voiceLinger(s)).toBeGreaterThan(1000);
  });

  it("what was done is on show well before its words leave", () => {
    const s = nextVoice(IDLE_VOICE, { kind: "done", what: "open", detail: "Spotify" });
    expect(VOICE_LEAVE_MS).toBeGreaterThan(100);
    expect(VOICE_LEAVE_MS * 5).toBeLessThan(voiceLinger(s)!);
  });

  it("the waveform follows the level, highest in the middle", () => {
    const quiet = waveBars(0, 9, 0);
    expect(quiet.every((h) => h === quiet[0])).toBe(true);
    const loud = waveBars(1, 9, 0);
    expect(loud).toHaveLength(9);
    expect(Math.max(...loud)).toBeLessThanOrEqual(1);
    expect(Math.min(...loud)).toBeGreaterThanOrEqual(0.12);
    expect(loud[4]).toBeGreaterThan(loud[0]);
  });
});


describe("every voice outcome Rust names has words", () => {
  const rust = readFileSync(join(__dirname, "../../../crates/astra-app/src/voice.rs"), "utf8");
  const codes = (fn: string) => {
    const out = new Set<string>();
    for (const m of rust.matchAll(new RegExp(`${fn}\\(\\s*app,\\s*(?:if \\w+ \\{ "(\\w+)" \\} else \\{ "(\\w+)" \\}|"(\\w+)")`, "g"))) for (const c of m.slice(1)) if (c) out.add(c);
    return [...out];
  };
  // What the island does itself (main.tsx's `show`) says these too.
  const done = [...codes("done"), "play", "pause", "next", "previous", "ok", "astraSettings", "record", "recordStop"];
  // Errors from the microphone and the model reach the island too.
  const errors = [...codes("fail"), "ai", "noMic", "denied", "model", "noSnip", "noRecord", "notRecording", "noView"];
  it.each([
    ["es-ES", es],
    ["en-US", en],
    ["ca-ES", ca],
  ])("%s", (_, cat) => {
    const v = (cat as unknown as { voice: { done: Record<string, unknown>; error: Record<string, unknown> } }).voice;
    expect(done.length).toBeGreaterThan(10);
    for (const d of done) expect(v.done[d], d).toBeDefined();
    for (const e of errors) expect(v.error[e], e).toBeDefined();
    const words = cat as unknown as { voice: Record<string, unknown> };
    for (const k of ["examples", "choose", "confirm"]) expect(words.voice[k], k).toBeDefined();
  });
});
