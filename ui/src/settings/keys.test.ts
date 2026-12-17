import { describe, expect, it } from "vitest";
import en from "../../../locales/en-US.json";
import es from "../../../locales/es-ES.json";
import ca from "../../../locales/ca-ES.json";
import pkg from "../../../package.json";
import { DEFAULT_NOTCH } from "../panel/notch";
import { DEFAULT_PAGES, type ViewId } from "../panel/router";
import { SELECTION_ACTIONS } from "../panel/selectionActions";
import { RECORD_ERRORS } from "../state/recording";
import { BACKUP_ERRORS, CONNECT_ERRORS, ERROR_CODES, FEATURE_GROUPS, FEATURES, ICLOUD_STEPS, LIVE_ERRORS, LIVE_STEPS, PAGES, PHONE_ERRORS, TODAY_ERRORS, UPDATE_ERRORS } from "./meta";

type T = { [k: string]: string | T };
const flat = (t: T, p = "", out: Set<string> = new Set()) => {
  for (const [k, v] of Object.entries(t)) {
    if (typeof v === "string") out.add(p + k);
    else flat(v, `${p}${k}.`, out);
  }
  return out;
};
const VIEWS: ViewId[] = ["approval", "notice", "notifications", "arrived", "agent", "media", "integrations", "clock", "timer", "note", "sound", "files", "fileArrived", "shot", "phone", "whatsNew", "back", "system", "chat", "palette", "inUse", "incoming", "game", "airpods", "shortcut", "dropTarget", "voice", "smartHome", "homeAlert", "printer", "dev", "now"];

// Keys built at run time (`settings.${page}.title`…) can't be found by reading
// the code, so every family is listed here and checked in both languages.
describe.each([
  ["en-US", en],
  ["es-ES", es],
  ["ca-ES", ca],
])("%s has words for", (_, catalogue) => {
  const keys = flat(catalogue as T);
  const has = (k: string) => keys.has(k) || keys.has(`${k}.other`);

  it("every Settings page (title and search words)", () => {
    for (const p of [...PAGES, "about"]) expect(has(`settings.${p}.title`), p).toBe(true);
    for (const p of PAGES) expect(has(`settings.${p}.keywords`), p).toBe(true);
  });

  it("every feature switch", () => {
    for (const f of FEATURES) {
      expect(has(`settings.features.${f}`), f).toBe(true);
      expect(has(`settings.features.${f}Hint`), f).toBe(true);
    }
  });

  it("every feature in exactly one group on Funciones, each group named", () => {
    const grouped = FEATURE_GROUPS.flatMap((g) => g.items);
    expect([...grouped].sort()).toEqual([...FEATURES].sort());
    expect(new Set(grouped).size).toBe(grouped.length);
    for (const g of FEATURE_GROUPS) expect(has(`settings.features.group.${g.id}`), g.id).toBe(true);
  });

  it("every error Rust can answer with", () => {
    expect(has("settings.errors.generic")).toBe(true);
    for (const c of ERROR_CODES) expect(has(`settings.errors.${c}`), c).toBe(true);
    for (const c of [...BACKUP_ERRORS, "generic"]) expect(has(`settings.backups.error.${c}`), c).toBe(true);
    for (const c of CONNECT_ERRORS) expect(has(`settings.connect.error.${c}`), c).toBe(true);
    for (const c of LIVE_ERRORS) expect(has(`settings.integrations.live.error.${c}`), c).toBe(true);
    for (const c of TODAY_ERRORS) expect(has(`settings.today.error.${c}`), c).toBe(true);
    for (const c of PHONE_ERRORS) expect(has(`settings.phone.error.${c}`), c).toBe(true);
    for (const c of [...UPDATE_ERRORS, "generic"]) expect(has(`settings.updates.error.${c}`), c).toBe(true);
    // How a transfer with the phone ended (crates/astra-app/src/phone.rs).
    for (const r of ["rejected", "busy", "pin", "tooMany", "identity", "network", "cancelled", "failed"]) {
      expect(has(`phone.failed.${r}`), r).toBe(true);
      expect(has(`phone.failedHint.${r}`), r).toBe(true);
    }
    for (const e of ["busy", "gone", "off", "other"]) expect(has(`phone.sendError.${e}`), e).toBe(true);
    // What the palette offers for selected text, and what the chat says when it is gone.
    for (const a of SELECTION_ACTIONS) for (const part of ["label", "keywords", "instruction"]) expect(has(`selection.${a}.${part}`), `${a}.${part}`).toBe(true);
    expect(has("chat.error.selectionGone")).toBe(true);
    // Why a dictation wrote nothing, or the model did not come (crates/astra-app/src/dictation.rs).
    for (const e of ["nothing", "noMic", "denied", "noModel", "model", "system", "busy", "disabled", "network", "disk", "corrupt", "cancelled"]) {
      expect(has(`dictation.error.${e}`), e).toBe(true);
    }
    // "Conectar" (settings/live.tsx): each platform's steps, what its key must read, its field.
    for (const [id, steps] of Object.entries(LIVE_STEPS)) {
      for (let n = 1; n <= steps; n++) expect(has(`settings.integrations.live.steps.${id}.${n}`), `${id}.${n}`).toBe(true);
      expect(has(`settings.integrations.live.steps.${id}.${steps + 1}`), `${id} has no extra step`).toBe(false);
      for (const k of ["need", "paste", "name", "about", "show"]) expect(has(`settings.integrations.live.${k}.${id}`), `${k}.${id}`).toBe(true);
    }
    // This version's news (shown after updating to it).
    const version = (pkg as { version: string }).version.replace(/[^0-9A-Za-z]/g, "_");
    expect(has(`whatsNew.v${version}.1`), version).toBe(true);
  });

  // Settings › Privacy and the setup's notice read these as `base.1`, `base.2`…
  // up to the first gap (shared/lines.ts, rowsOf in pages.tsx): a list
  // renumbered by hand must stay 1…N, each table row with every column, and
  // no two entries saying the same.
  it("every numbered list whole: 1…N, no gaps, every column, no repeats", () => {
    const lists: [string, string[] | null][] = [
      ["settings.privacy.leaves", ["what", "to", "sent", "when"]],
      ["settings.privacy.keeps", ["what", "where", "howLong"]],
      ["settings.privacy.security", null],
      ["settings.privacy.delete", null],
      ["setup.consent.does", null],
      ["setup.consent.leaves", null],
      ["setup.consent.keeps", null],
      ["setup.consent.never", null],
    ];
    for (const [base, cols] of lists) {
      const node = base.split(".").reduce<unknown>((d, k) => (d as T)[k], catalogue) as T;
      const ids = Object.keys(node);
      expect(ids.length, base).toBeGreaterThan(0);
      expect(ids, base).toEqual(ids.map((_, i) => String(i + 1)));
      const texts = ids.map((id) => {
        const entry = node[id];
        if (!cols) return entry as string;
        expect(Object.keys(entry as T).sort(), `${base}.${id}`).toEqual([...cols].sort());
        return cols.map((c) => (entry as T)[c]).join(" | ");
      });
      expect(new Set(texts).size, `${base} repeats an entry`).toBe(texts.length);
    }
  });

  it("every view of the drop (page dots)", () => {
    for (const v of VIEWS) expect(has(`panel.view.${v}`), v).toBe(true);
  });

  it("every state shown with a built key", () => {
    for (const a of ["allowed", "denied", "unspecified", "unavailable"]) {
      expect(has(`settings.notifications.accessHint.${a}`), a).toBe(true);
      expect(has(`settings.notifications.accessState.${a}`), a).toBe(true);
    }
    for (const q of ["doNotDisturb", "quietTime", "presenting"]) expect(has(`settings.notifications.quietNow.${q}`), q).toBe(true);
    for (const b of ["auto", "onBattery", "off"]) expect(has(`settings.system.batterySaverHint.${b}`), b).toBe(true);
    for (const g of ["fine", "normal", "wide"]) expect(has(`settings.drop.grabSize.${g}`), g).toBe(true);
    for (const n of ["primary", "cursor", "chosen"]) expect(has(`settings.drop.screenHint.${n}`), n).toBe(true);
    for (const e of ["agentNeeds", "agentFinished", "agentError", "chatReply", "chatAsk", "chatAction", "chatFiles", "notification", "notice", "integration", "timerDone", "fileArrived", "eventSoon", "phoneOffer"])
      expect(has(`settings.notifications.what.${e}`), e).toBe(true);
    // The chat's actions (crates/astra-core/src/actions.rs): their names, cards and failures.
    const kinds = ["openApp", "openSettings", "openLink", "searchFiles", "openFile", "readFile", "media", "volume", "doNotDisturb", "screenshot", "clipboard"];
    for (const k of kinds) {
      expect(has(`settings.ai.action.${k}`), k).toBe(true);
      expect(has(`settings.ai.actionHint.${k}`), k).toBe(true);
    }
    for (const k of ["openApp", "openSettings", "openLink", "searchFiles", "openFile", "reveal", "readFile", "media", "dndOn", "dndOff", "screenshot", "clipboard"])
      expect(has(`chat.act.${k}`), k).toBe(true);
    for (const k of ["set", "up", "down", "check", "mute", "unmute", "now", "muted"]) expect(has(`chat.act.volume.${k}`), k).toBe(true);
    for (const k of ["playPause", "play", "pause", "next", "previous"]) expect(has(`chat.mediaAction.${k}`), k).toBe(true);
    for (const k of ["ask", "running", "done", "denied", "failed"]) expect(has(`chat.actState.${k}`), k).toBe(true);
    for (const k of ["searchFiles", "readFile", "screenshot"]) expect(has(`chat.actShare.${k}`), k).toBe(true);
    for (const c of ["off", "noApp", "ambiguous", "notAllowed", "notFound", "program", "fileUnsupported", "too-large", "unsupported", "noMedia", "noAudio", "notInstalled", "clipboard", "capture", "invalid", "stopped", "system"])
      expect(has(`chat.actError.${c}`), c).toBe(true);
    for (const w of ["unsupported", "tooLarge"]) expect(has(`chat.drop.why.${w}`), w).toBe(true);
    // A new capture and a screen recording (Shot.tsx, state/recording.ts).
    for (const a of ["copy", "edit", "send", "ask", "save", "open", "reveal"]) expect(has(`shot.action.${a}`), a).toBe(true);
    for (const e of [...RECORD_ERRORS, "other"]) expect(has(`record.failed.${e}`), e).toBe(true);
    for (const w of ["maxLength", "diskFull"]) expect(has(`record.stopped.${w}`), w).toBe(true);
    for (const v of ["actions", "files"]) expect(has(`settings.drop.shotAfterHint.${v}`), v).toBe(true);
    // iCloud's «Conectar» (settings/icloud.tsx): each step, and no extra one.
    for (let n = 1; n <= ICLOUD_STEPS; n++) expect(has(`settings.apple.icloudSteps.${n}`), `icloud step ${n}`).toBe(true);
    expect(has(`settings.apple.icloudSteps.${ICLOUD_STEPS + 1}`)).toBe(false);
    for (const f of ["screenshot", "download", "phone", "recording", "iphone"]) {
      expect(has(`files.source.${f}`), f).toBe(true);
      expect(has(`files.arrived.${f}`), f).toBe(true);
    }
    for (const p of ["ask", "always", "never"]) expect(has(`settings.ai.policy.${p}`), p).toBe(true);
    for (const c of ["billing", "rateLimited", "model", "noModel", "unauthorized", "noKey", "network", "offline", "overloaded", "fileUnsupported"])
      expect(has(`chat.why.${c}`), c).toBe(true);
    for (const k of ["clear", "partly", "cloudy", "fog", "drizzle", "rain", "snow", "showers", "storm"]) expect(has(`today.sky.${k}`), k).toBe(true);
    for (const k of ["ctrl", "alt", "shift", "space"]) expect(has(`settings.keys.${k}`), k).toBe(true);
    for (const m of ["full", "balanced", "minimal", "reduced"]) expect(has(`settings.motion.note.${m}`), m).toBe(true);
    for (const s of ["on", "off", "stale", "problem", "unknown"]) expect(has(`settings.claude.state.${s}`), s).toBe(true);
    for (const ai of ["anthropic", "openai", "gemini", "openrouter", "ollama", "lmstudio"]) expect(has(`settings.ai.about.${ai}`), ai).toBe(true);
    for (const ai of ["anthropic", "openai", "gemini", "openrouter"]) expect(has(`settings.ai.keyHint.${ai}`), ai).toBe(true);
    for (const r of ["billing", "rateLimited", "overloaded", "network", "offline", "noKey", "unauthorized", "model", "noModel", "fileUnsupported"]) {
      expect(has(`chat.reason.${r}`), r).toBe(true);
    }
    for (const e of ["generic", "network", "signature", "install", "busy", "notConfigured", "unsupported", "noUpdate"]) {
      expect(has(`settings.updates.error.${e}`), e).toBe(true);
    }
    for (const p of DEFAULT_PAGES) expect(has(`settings.drop.page.${p.id}`), p.id).toBe(true);
    for (const n of DEFAULT_NOTCH) expect(has(`settings.drop.notchItem.${n.id}`), n.id).toBe(true);
    // The island's words for live integrations (state/live.ts liveWords; Rust's kinds).
    const liveKinds = { deploy: ["building", "error", "canceled"], money: ["paid", "failed", "refund", "dispute", "subscribed", "unsubscribed"], booking: ["booked", "cancelled", "rescheduled"] };
    for (const [source, kinds] of Object.entries(liveKinds)) for (const k of kinds) expect(has(`bubble.live.${source}.${k}`), `${source}.${k}`).toBe(true);
    for (const tool of ["claude", "codex", "cursor"]) {
      expect(has(`settings.claude.tool.${tool}`), tool).toBe(true);
      expect(has(`settings.claude.toolNote.${tool}`), tool).toBe(true);
      expect(has(`agent.name.${tool}`), tool).toBe(true);
    }
  });
});
