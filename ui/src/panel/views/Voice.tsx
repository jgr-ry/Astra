// «Oye ASTRA» in the island (state/voice.ts): «Te escucho…» with the voice's
// live waveform and the microphone's dot, «Un momento…» with what was heard,
// then what was done — or the AI's answer, written here and read aloud with
// a button to stop it. Esc, a click on it or «Cerrar» stops and closes.

import { For, onCleanup, Show, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import { Mascot } from "../../bodies/bubble/Mascot";
import type { MascotPose } from "../../state/mascot";
import type { VoiceStore } from "../../state/voice";
import type { ViewSpec } from "../Panel";
import "./voice.css";

const WIDTH = 440;

export function voiceView(catalog: Catalog, store: VoiceStore): ViewSpec {
  return {
    id: "voice",
    get size() {
      const s = store.state();
      if (s.phase === "answer") return { width: WIDTH, height: s.answer.length > 140 ? 236 : 188 };
      return { width: WIDTH, height: s.heard && s.phase !== "listening" ? 132 : 112 };
    },
    // The answer is being read: no closing by itself under the reader.
    get pinned() {
      return store.state().speaking;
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
    return props.catalog.t(`voice.done.${v.what ?? "ok"}`, { detail: d });
  };

  return (
    <div class="vo" data-phase={s().phase} data-speaking={s().speaking ? "" : undefined} onClick={() => s().speaking && props.store.stopSpeaking()}>
      <div class="vo-row">
        {/* The orb itself, large: it listens, thinks, speaks, cheers or worries. */}
        <span class="vo-orb" aria-hidden="true" style={{ "--level": String(s().phase === "listening" ? props.store.level() : 0) }}>
          <Mascot pose={orbPose()} look={0} away={false} size="large" paused={false} />
        </span>
        <div class="vo-text">
          <span class="vo-title" role="status" aria-live="polite">
            {title()}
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
      <Show when={s().phase === "answer" && s().answer}>
        <p class="vo-answer">
          <Answer text={s().answer} />
        </p>
      </Show>
    </div>
  );
}
