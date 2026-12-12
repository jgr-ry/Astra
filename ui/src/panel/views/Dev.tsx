// «Programación» (crates/astra-app/src/dev.rs, state/dev.ts): the local
// development servers up now — their name, project and port, with «Abrir»
// (the browser at localhost), «Copiar» (the address) and «Parar», which asks
// «¿Parar?» first and only then ends that very process — and the builds
// going on or just ended: what runs, how long, how it ended; with `astra
// run`, cargo's progress and the errors, each one a tap away from VS Code
// at its file and line. Rows come in on a spring one after another; a
// server stopped folds away (shared/leave.ts). Reduced motion: a short fade.

import { createSignal, For, Show, type JSX } from "solid-js";
import type { DevBuild, DevServer } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { leave } from "../../shared/leave";
import { buildFraction, buildLabel, elapsed, type DevStore } from "../../state/dev";
import type { ViewSpec } from "../Panel";
import "./dev.css";

const WIDTH = 440;
/** The heading, a section's title and the padding. */
const CHROME_H = 44;
const SECTION_H = 26;
const ROW_H = 58;
const ERROR_H = 30;
/** Errors on show per build before the list scrolls. */
const ERRORS_SHOWN = 4;
const MAX_H = 380;

/** The view's height for what it lists. */
export function devHeight(servers: number, builds: DevBuild[]): number {
  let h = CHROME_H;
  if (servers) h += SECTION_H + servers * ROW_H;
  if (builds.length) {
    h += SECTION_H + builds.length * ROW_H;
    h += builds.reduce((n, b) => n + Math.min(b.diagnostics.length, ERRORS_SHOWN) * ERROR_H, 0);
  }
  return Math.min(MAX_H, Math.max(150, h));
}

export function devView(catalog: Catalog, store: DevStore): ViewSpec {
  return {
    id: "dev",
    get size() {
      const n = store.now();
      return { width: WIDTH, height: devHeight(n.servers.length, n.builds) };
    },
    render: () => <DevPage catalog={catalog} store={store} />,
  };
}

function DevPage(props: { catalog: Catalog; store: DevStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`dev.${k}`, a);
  const n = () => props.store.now();
  // Newest builds first.
  const builds = () => [...n().builds].sort((a, b) => b.startedMs - a.startedMs);
  return (
    <section class="dv" aria-label={t("title")}>
      <h2 class="dv-head">{t("title")}</h2>
      <div class="dv-scroll">
        <Show when={n().servers.length > 0}>
          <h3 class="dv-section">{t("servers")}</h3>
          <ul class="dv-list">
            <For each={n().servers}>{(s, i) => <ServerRow catalog={props.catalog} store={props.store} server={s} index={i()} />}</For>
          </ul>
        </Show>
        <Show when={builds().length > 0}>
          <h3 class="dv-section">{t("builds")}</h3>
          <ul class="dv-list">
            <For each={builds()}>{(b, i) => <BuildRow catalog={props.catalog} store={props.store} build={b} index={i() + n().servers.length} />}</For>
          </ul>
        </Show>
        <Show when={n().servers.length === 0 && builds().length === 0}>
          <p class="dv-empty">{t("nothing")}</p>
        </Show>
      </div>
    </section>
  );
}

function ServerRow(props: { catalog: Catalog; store: DevStore; server: DevServer; index: number }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`dev.${k}`, a);
  const s = () => props.server;
  const [sure, setSure] = createSignal(false);
  const [copied, setCopied] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  let row: HTMLLIElement | undefined;
  let sureTimer: number | undefined;
  const stop = async () => {
    // The first tap asks; the second (within a few seconds) stops it.
    if (!sure()) {
      setSure(true);
      window.clearTimeout(sureTimer);
      sureTimer = window.setTimeout(() => setSure(false), 4000);
      return;
    }
    window.clearTimeout(sureTimer);
    setSure(false);
    const ok = await props.store.stop(s().pid, s().port);
    if (ok) leave([row], () => {});
    else {
      setFailed(true);
      window.setTimeout(() => setFailed(false), 2600);
    }
  };
  const copy = async () => {
    if (await props.store.copy(s().port)) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    }
  };
  const name = () => s().title || s().project || s().name;
  const line = () => {
    const parts = [s().project && s().title ? s().project : null, s().name, `localhost:${s().port}`];
    if (s().onNetwork) parts.push(t("network"));
    return parts.filter(Boolean).join(" · ");
  };
  return (
    <li class="dv-row" ref={row} style={{ "--i": Math.min(props.index, 6) }}>
      <span class="dv-glyph dv-glyph-server" aria-hidden="true">
        <svg viewBox="0 0 24 24">
          <path d="M4.5 5h15A1.5 1.5 0 0 1 21 6.5v11a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5v-11A1.5 1.5 0 0 1 4.5 5ZM3 9h18" />
        </svg>
        <i class="dv-live" />
      </span>
      <span class="dv-main">
        <span class="dv-title" title={name()}>
          {name()}
        </span>
        <span class="dv-line" data-error={failed() ? "" : undefined}>
          {failed() ? t("stopFailed") : line()}
        </span>
      </span>
      <span class="dv-actions">
        <button class="dv-btn" onClick={() => props.store.open(s().port)} title={`http://localhost:${s().port}/`}>
          {t("open")}
        </button>
        <button class="dv-btn" onClick={() => void copy()} data-done={copied() ? "" : undefined}>
          {copied() ? t("copied") : t("copy")}
        </button>
        <button class="dv-btn dv-stop" data-sure={sure() ? "" : undefined} onClick={() => void stop()} aria-label={sure() ? t("stopSure", { name: s().name }) : t("stop")}>
          {sure() ? t("stopAsk") : t("stop")}
        </button>
      </span>
    </li>
  );
}

function BuildRow(props: { catalog: Catalog; store: DevStore; build: DevBuild; index: number }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`dev.${k}`, a);
  const b = () => props.build;
  const running = () => b().state === "running";
  const [missing, setMissing] = createSignal<number | null>(null);
  const status = () => {
    const x = b();
    const took = elapsed((x.endedMs ?? props.store.clock()) - x.startedMs);
    switch (x.state) {
      case "running":
        return x.progress ? t("runningProgress", { action: t(`action.${x.action}`), done: x.progress[0], total: x.progress[1], time: took }) : t("running", { action: t(`action.${x.action}`), time: took });
      case "ok":
        return x.warnings > 0 ? t("okWarnings", { time: took, count: x.warnings }) : t("ok", { time: took });
      case "failed":
        return x.errors > 0 ? t("failedErrors", { count: x.errors, time: took }) : t("failed", { time: took });
      case "stopped":
        return t("stopped", { time: took });
      default:
        return t("ended", { time: took });
    }
  };
  const goTo = async (i: number) => {
    if (!(await props.store.openError(b().id, i))) {
      setMissing(i);
      window.setTimeout(() => setMissing(null), 2600);
    }
  };
  const where = (d: DevBuild["diagnostics"][number]) => {
    const file = d.file.replace(/\\/g, "/").split("/").slice(-2).join("/");
    return d.line ? `${file}:${d.line}` : file;
  };
  return (
    <li class="dv-row dv-build" data-state={b().state} style={{ "--i": Math.min(props.index, 6) }}>
      <div class="dv-build-head">
        <span class="dv-glyph dv-glyph-build" aria-hidden="true">
          <svg viewBox="0 0 24 24">
            <circle class="dv-track" cx="12" cy="12" r="9.5" />
            <Show when={running()}>
              <circle
                class="dv-ring"
                data-unknown={buildFraction(b()) === null ? "" : undefined}
                cx="12"
                cy="12"
                r="9.5"
                stroke-dasharray="59.7"
                stroke-dashoffset={String(59.7 * (1 - (buildFraction(b()) ?? 0.28)))}
              />
            </Show>
            <Show when={b().state === "ok"}>
              <path class="dv-mark" d="M7.8 12.4l2.8 2.8 5.6-6" />
            </Show>
            <Show when={b().state === "failed"}>
              <path class="dv-mark" d="M9 9l6 6M15 9l-6 6" />
            </Show>
            <Show when={running()}>
              <path class="dv-code" d="M9.6 9.2 7 12l2.6 2.8M14.4 9.2 17 12l-2.6 2.8" />
            </Show>
            <Show when={b().state === "stopped" || b().state === "ended"}>
              <path class="dv-mark" d="M8 12h8" />
            </Show>
          </svg>
        </span>
        <span class="dv-main">
          <span class="dv-title" title={b().command}>
            {buildLabel(b())}
          </span>
          <span class="dv-line">{status()}</span>
        </span>
        <Show when={!b().detailed && running()}>
          <span class="dv-hint" title={t("runHint")}>
            {t("runShort")}
          </span>
        </Show>
      </div>
      <Show when={b().diagnostics.length > 0}>
        <ul class="dv-errors" data-scroll={b().diagnostics.length > ERRORS_SHOWN ? "" : undefined}>
          <For each={b().diagnostics}>
            {(d, i) => (
              <li>
                <button class="dv-error" data-severity={d.severity} onClick={() => void goTo(i())} title={t("openInCode")}>
                  <span class="dv-where">{missing() === i() ? t("fileGone") : where(d)}</span>
                  <span class="dv-msg">{d.code ? `${d.code} · ${d.message}` : d.message}</span>
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </li>
  );
}
