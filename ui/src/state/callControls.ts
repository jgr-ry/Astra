// The call page's buttons (crates/astra-app/src/call_controls.rs): what the
// call's app allows (hang up: Teams and Zoom only), whether its microphone is
// muted, and the three actions. Asked for each time the page shows a call.
//
// In a plain browser (`?call`, `?call=Teams`, `?call=Zoom`) the answers are
// faked from the app's name, so the page can be looked at without Windows.

import { createSignal, type Accessor } from "solid-js";
import { callBridge, IS_TAURI, type CallInfo, type CallTarget, type HangUpOutcome } from "../shared/bridge";

/** What the page says after an action: the app asks to confirm (Zoom), the
 *  app was brought forward to hang up there, its window was not found, or an
 *  action failed. */
export type CallNote = "confirm" | "hangUpThere" | "notFound" | "failed" | null;

export interface CallControls {
  info: Accessor<CallInfo | null>;
  note: Accessor<CallNote>;
  busy: Accessor<boolean>;
  /** Reads what the app allows and the microphone again (a new call). */
  load(target: CallTarget): Promise<void>;
  toggleMute(target: CallTarget): Promise<void>;
  hangUp(target: CallTarget): Promise<HangUpOutcome | null>;
  open(target: CallTarget): Promise<boolean>;
}

/** The browser preview's answer, from the name (Windows decides in ASTRA). */
export function previewInfo(name: string): CallInfo {
  const n = name.toLowerCase();
  const app = n.includes("teams") ? "teams" : n.includes("zoom") ? "zoom" : n.includes("discord") ? "discord" : "other";
  return {
    app,
    hangUp: app === "teams" ? "direct" : app === "zoom" ? "confirm" : null,
    canOpen: true,
    mute: { muted: false, scope: "app" },
    icon: null,
  };
}

/** What the note says once "Colgar" did `outcome` (`confirm`: Zoom asks first). */
export function noteAfterHangUp(outcome: HangUpOutcome | null, how: CallInfo["hangUp"]): CallNote {
  if (outcome === "sent") return how === "confirm" ? "confirm" : null;
  if (outcome === "opened") return "hangUpThere";
  if (outcome === "notFound") return "notFound";
  return "failed";
}

export function createCallControls(): CallControls {
  const [info, setInfo] = createSignal<CallInfo | null>(null);
  const [note, setNote] = createSignal<CallNote>(null);
  const [busy, setBusy] = createSignal(false);
  let asked = 0;
  return {
    info,
    note,
    busy,
    async load(target) {
      const n = ++asked;
      setNote(null);
      if (!IS_TAURI) {
        setInfo(previewInfo(target.name));
        return;
      }
      const r = await callBridge.info(target);
      if (n === asked) setInfo(r.ok ? r.value : null);
    },
    async toggleMute(target) {
      const now = info();
      if (!now || busy()) return;
      const want = !now.mute.muted;
      if (!IS_TAURI) {
        setInfo({ ...now, mute: { ...now.mute, muted: want } });
        return;
      }
      setBusy(true);
      const r = await callBridge.mute(target, want);
      setBusy(false);
      const latest = info();
      if (r.ok && latest) setInfo({ ...latest, mute: r.value });
      setNote(r.ok ? null : "failed");
    },
    async hangUp(target) {
      const now = info();
      if (!now?.hangUp || busy()) return null;
      if (!IS_TAURI) {
        setNote(noteAfterHangUp("sent", now.hangUp));
        return "sent";
      }
      setBusy(true);
      const r = await callBridge.hangUp(target);
      setBusy(false);
      const outcome = r.ok ? r.value : null;
      setNote(noteAfterHangUp(outcome, now.hangUp));
      return outcome;
    },
    async open(target) {
      if (!IS_TAURI) return true;
      const r = await callBridge.focus(target);
      const ok = r.ok && r.value;
      setNote(ok ? null : "notFound");
      return ok;
    },
  };
}
