// «Oye ASTRA» in the island (state/voice.ts): «Te escucho…» with the voice's
// live waveform and the microphone's dot, «Un momento…» with what was heard,
// then what was done — or the AI's answer, written here and read aloud with
// a button to stop it. Several apps that fit are shown to tap; an action the
// AI asks for while answering is allowed (or not) here, as on the chat's
// card. Esc, a click on it or «Cerrar» stops and closes.

import { createEffect, For, onCleanup, Show, type JSX } from "solid-js";
import { IS_TAURI, voiceBridge } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { Mascot } from "../../bodies/bubble/Mascot";
import type { MascotPose } from "../../state/mascot";
import type { VoiceStore } from "../../state/voice";
import type { ViewSpec } from "../Panel";
import { actionTitle } from "./Chat";
import "./voice.css";

const WIDTH = 440;

export function voiceView(catalog: Catalog, store: VoiceStore): ViewSpec {
  return {
    id: "voice",
    get size() {
      const s = store.state();
      if (s.phase === "answer") return { width: WIDTH, height: (s.answer.length > 140 ? 236 : 188) + (s.confirm ? 52 : 0) };
      // The apps to choose from, or what can be said instead: a row more.
      const more = s.phase === "choose" || (s.phase === "error" && s.code === "notUnderstood") ? 46 : 0;
      return { width: WIDTH, height: (s.heard && s.phase !== "listening" ? 132 : 112) + more };
    },
    // The answer is being read, or a choice waits: no closing by itself under it.
    get pinned() {
      const s = store.state();
      return s.speaking || s.phase === "choose" || s.confirm !== null;
    },
    render: () => <Voice catalog={catalog} store={store} />,
  };
}

const MIC = "M12 3.5a2.6 2.6 0 0 1 2.6 2.6v5.3a2.6 2.6 0 0 1-5.2 0V6.1A2.6 2.6 0 0 1 12 3.5ZM6.8 11.2a5.2 5.2 0 0 0 10.4 0M12 16.6v3.4M9 20h6";
const STOP = "M8 8h8v8H8Z";

/** **bold** in an answer, the rest as written (never HTML). */
function Answer(props: { text: string }): JSX.Element {
  const parts = () => props.text.replace(/^#+\s*/gm, "").replace(/`/g, "").split(/\*\*(.+?)\*\*/g);
  return <For each={parts()}>{(p, i) => (i() % 2 === 1 ? <b>{p}</b> : <>{p.replace(/[*_]/g, "")}</>)}</For>;
}

function Voice(props: { catalog: Catalog; store: VoiceStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`voice.${k}`, a);
  const s = () => props.store.state();
  /** What the orb does: listens, speaks (thinking too), cheers, worries. */
  const orbPose = (): MascotPose => {
    const v = s();
    if (v.phase === "listening") return "listening";
    if (v.phase === "done") return "cheer";
    if (v.phase === "error") return "worried";
    if (v.phase === "thinking" || v.speaking || (v.phase === "answer" && v.writing)) return "speaking";
    return "idle";
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape" && s().phase !== "idle") props.store.dismiss();
  };
  window.addEventListener("keydown", onKey);
  onCleanup(() => window.removeEventListener("keydown", onKey));

  const title = () => {
    const v = s();
    switch (v.phase) {
      case "listening":
        return t("listening");
      case "thinking":
        return t("thinking");
      case "answer":
        return v.writing && !v.answer ? t("asking") : v.speaking ? t("speaking") : t("answered");
      case "done":
        return doneText();
      case "choose":
        return t("choose");
      case "error":
        return props.catalog.t(`voice.error.${v.code ?? "system"}`, { detail: v.detail ?? "" });
      default:
        return "";
    }
  };
  const doneText = () => {
    const v = s();
    const d = v.detail ?? "";
    if (v.what === "timer") {
      const sec = Number(d) || 0;
      return sec >= 60 && sec % 60 === 0 ? t("done.timer", { count: sec / 60 }) : t("done.timerSeconds", { count: sec });
    }
    if (v.what === "mode") return t(`done.mode.${["work", "game", "night"].includes(d) ? d : "normal"}`);
    // A Windows Settings page by its name in the palette.
    if (v.what === "winSettings") return t("done.winSettings", { detail: props.catalog.t(`palette.windowsSettings.${d}`) });
    // "17:30" the user's way (12- or 24-hour); "2026-12-06" → "domingo, 6 de diciembre".
    if (v.what === "time") return t("done.time", { detail: props.catalog.clock(d) });
    if (v.what === "date") {
      const [y, m, day] = d.split("-").map(Number);
      const when = new Date(y || 2000, (m || 1) - 1, day || 1);
      return t("done.date", { detail: props.catalog.date(when, { weekday: "long", day: "numeric", month: "long" }) });
    }
    return props.catalog.t(`voice.done.${v.what ?? "ok"}`, { detail: d });
  };
  // The time and the date are said aloud as well, once each (Rust reads only
  // with "Responder en voz alta" on).
  let said: unknown = null;
  createEffect(() => {
    const v = s();
    if (!IS_TAURI || v.phase !== "done" || (v.what !== "time" && v.what !== "date") || said === v) return;
    said = v;
    void voiceBridge.speak(doneText());
  });

  return (
    <div
      class="vo"
      data-phase={s().phase}
      data-code={s().code ?? undefined}
      data-speaking={s().speaking ? "" : undefined}
      data-leaving={props.store.leaving() ? "" : undefined}
      onClick={() => s().speaking && props.store.stopSpeaking()}>
      <div class="vo-row">
        {/* The orb itself, large: it listens, thinks, speaks, cheers or worries. */}
        <span class="vo-orb" aria-hidden="true" style={{ "--level": String(s().phase === "listening" ? props.store.level() : 0) }}>
          <Mascot pose={orbPose()} look={0} away={false} size="large" paused={false} />
        </span>
        <div class="vo-text">
          <span class="vo-title" role="status" aria-live="polite">
            {/* New words come in with the indicators' spring (and blur); a
                failure gives a small shake (voice.css). */}
            <Show when={title()} keyed>
              {(text) => <span class="vo-words">{text}</span>}
            </Show>
          </span>
          <Show when={s().heard && s().phase !== "listening"}>
            <span class="vo-heard">«{s().heard}»</span>
          </Show>
          <Show when={s().phase === "listening"}>
            <span class="vo-hint">{t("listeningHint")}</span>
          </Show>
        </div>
        <Show when={s().phase === "listening"}>
          {/* ASTRA's own microphone at work (Windows shows its own too). */}
          <span class="vo-mic" title={t("micOn")} aria-label={t("micOn")}>
            <svg viewBox="0 0 24 24">
              <path d={MIC} />
            </svg>
          </span>
        </Show>
        <Show
          when={s().speaking}
          fallback={
            <button
              class="pill vo-close"
              onClick={(e) => {
                e.stopPropagation();
                props.store.dismiss();
              }}
            >
              {t(s().phase === "listening" ? "cancel" : "close")}
            </button>
          }
        >
          <button
            class="pill vo-close"
            aria-label={t("stop")}
            onClick={(e) => {
              e.stopPropagation();
              props.store.stopSpeaking();
            }}
          >
            <svg viewBox="0 0 24 24" class="vo-stop" aria-hidden="true">
              <path d={STOP} />
            </svg>
            {t("stop")}
          </button>
        </Show>
      </div>
      {/* What can be said instead (no AI to ask, or it is not asked). */}
      <Show when={s().phase === "error" && s().code === "notUnderstood"}>
        <p class="vo-more">{t("examples")}</p>
      </Show>
      {/* Several apps fit: the one tapped opens. */}
      <Show when={s().phase === "choose"}>
        <div class="vo-choices" role="group" aria-label={t("choose")}>
          <For each={s().choices}>
            {(app) => (
              <button
                class="pill vo-choice"
                onClick={(e) => {
                  e.stopPropagation();
                  props.store.choose(app);
                }}
              >
                {app.name}
              </button>
            )}
          </For>
        </div>
      </Show>
      {/* The AI asks to do something that is not harmless: allowed here, or not. */}
      <Show when={s().confirm}>
        {(c) => (
          <div class="vo-confirm" role="group" aria-label={t("confirm")}>
            <span class="vo-confirm-text">
              <span class="vo-confirm-title">{actionTitle((k, a) => props.catalog.t(k, a), c())}</span>
              <span class="vo-confirm-sub">{t("confirm")}</span>
            </span>
            <button
              class="pill primary"
              onClick={(e) => {
                e.stopPropagation();
                props.store.answerConfirm("once");
              }}
            >
              {props.catalog.t("chat.allow")}
            </button>
            <button
              class="pill"
              onClick={(e) => {
                e.stopPropagation();
                props.store.answerConfirm("no");
              }}
            >
              {props.catalog.t("chat.deny")}
            </button>
          </div>
        )}
      </Show>
      <Show when={s().phase === "answer" && s().answer}>
        <p class="vo-answer">
          <Answer text={s().answer} />
        </p>
      </Show>
    </div>
  );
}
