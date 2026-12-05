import { describe, expect, it } from "vitest";
import { isNight, lookAt, MASCOT_TIMING, nextNightChange, poke, poseAt, previewPose, react, start } from "./mascot";

const day = { music: false, night: false };
const T = MASCOT_TIMING;

describe("the mascot", () => {
  it("dozes off after a few minutes without a poke, and says when", () => {
    const s = start(0);
    expect(poseAt(s, day, 1_000)).toEqual({ pose: "idle", nextAt: T.sleepAfter });
    expect(poseAt(s, day, T.sleepAfter).pose).toBe("sleep");
    expect(poseAt(s, day, T.sleepAfter).nextAt).toBeNull();
  });

  it("naps much sooner at night", () => {
    const s = start(0);
    const night = { music: false, night: true };
    expect(poseAt(s, night, T.nightNap - 1).pose).toBe("idle");
    expect(poseAt(s, night, T.nightNap).pose).toBe("sleep");
  });

  it("wakes up with a stretch, then is idle again", () => {
    const asleep = start(0);
    const now = T.sleepAfter + 10;
    const woken = poke(asleep, day, now);
    expect(poseAt(woken, day, now)).toEqual({ pose: "stretch", nextAt: now + T.stretch });
    expect(poseAt(woken, day, now + T.stretch).pose).toBe("idle");
    // Poked while awake: no stretch, the doze is put off.
    const awake = poke(start(0), day, 1_000);
    expect(awake.reaction).toBeNull();
    expect(poseAt(awake, day, T.sleepAfter + 500).pose).toBe("idle");
  });

  it("bobs while music plays and never sleeps through it", () => {
    const s = start(0);
    const music = { music: true, night: false };
    expect(poseAt(s, music, 10 * T.sleepAfter)).toEqual({ pose: "music", nextAt: null });
    expect(poseAt(s, { music: true, night: true }, 10 * T.sleepAfter).pose).toBe("music");
  });

  it("cheers and worries for a moment, waking up for it", () => {
    const asleep = start(0);
    const now = 2 * T.sleepAfter;
    const cheer = react(asleep, "cheer", now);
    expect(poseAt(cheer, { music: true, night: false }, now).pose).toBe("cheer");
    expect(poseAt(cheer, day, now + T.cheer).pose).toBe("idle");
    // A failure during a cheer does not cut it short; a cheer replaces worry.
    expect(poseAt(react(cheer, "worried", now + 100), day, now + 200).pose).toBe("cheer");
    const worried = react(start(0), "worried", 10);
    expect(poseAt(worried, day, 20)).toEqual({ pose: "worried", nextAt: 10 + T.worried });
    expect(poseAt(react(worried, "cheer", 30), day, 40).pose).toBe("cheer");
  });

  it("knows when it is night, and when that changes", () => {
    expect(isNight(new Date(2026, 0, 5, 23, 30))).toBe(true);
    expect(isNight(new Date(2026, 0, 5, 6, 59))).toBe(true);
    expect(isNight(new Date(2026, 0, 5, 7, 0))).toBe(false);
    expect(isNight(new Date(2026, 0, 5, 15, 0))).toBe(false);
    expect(nextNightChange(new Date(2026, 0, 5, 15, 12))).toBe(new Date(2026, 0, 5, 23, 0).getTime());
    expect(nextNightChange(new Date(2026, 0, 5, 23, 40))).toBe(new Date(2026, 0, 6, 7, 0).getTime());
    expect(nextNightChange(new Date(2026, 0, 6, 2, 0))).toBe(new Date(2026, 0, 6, 7, 0).getTime());
  });

  it("looks towards the pointer in a few coarse steps", () => {
    expect(lookAt(500, 500)).toBe(0);
    expect(lookAt(1_200, 500)).toBe(1);
    expect(lookAt(-900, 500)).toBe(-1);
    expect(lookAt(620, 500)).toBe(0.5);
    expect(lookAt(470, 500)).toBe(0);
  });

  it("previews only the poses it has", () => {
    expect(previewPose("cheer")).toBe("cheer");
    expect(previewPose("dance")).toBeNull();
    expect(previewPose(null)).toBeNull();
  });
});
