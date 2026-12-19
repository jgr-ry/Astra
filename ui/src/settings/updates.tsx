// Settings › Updates: this version, a look for a newer one, and installing it
// (crates/astra-app/src/updates.rs). Every package is signed: one whose
// signature does not match ASTRA's key is never installed.

import { Reveal } from "./apple";
import { createSignal, Show, type JSX } from "solid-js";
import { aboutBridge, NOT_IN_ASTRA, on, updateBridge, type UpdateAvailable, type UpdateProgress } from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { UPDATE_ERRORS } from "./meta";
import type { SettingsStore } from "./store";
import { Button, Group, Page, Row, Toggle } from "./controls";

type P = { store: SettingsStore };

type State =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current" }
  | { kind: "available"; update: UpdateAvailable }
  | { kind: "installing"; update: UpdateAvailable; progress: UpdateProgress | null }
  | { kind: "error"; code: string; update?: UpdateAvailable };

const ERRORS = UPDATE_ERRORS;
/** Where every version is published, with its notes and installer. */
const RELEASES = "https://github.com/jgr-ry/Astra/releases";

// The page's state lives with the window, not the page: a download takes
// minutes, and the user may look at another page meanwhile and come back to
// its progress (and must not be offered "Check" while Rust is still
// downloading). Progress events are listened for from the first page on.
const [state, setState] = createSignal<State>({ kind: "idle" });
let listening = false;
function listen() {
  if (listening) return;
  listening = true;
  void on<UpdateProgress>("astra://update", (p) =>
    setState((st) => (st.kind === "installing" ? { ...st, progress: p } : st)),
  );
}

export function UpdatesPage(props: P): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.updates.${k}`, a);
  const s = () => props.store.snap()!;
  const info = () => s().updates ?? { current: s().version, configured: false, host: null, supported: false };
  listen();

  const errorText = (code: string) => t(`error.${ERRORS.includes(code) ? code : "generic"}`);
  const size = (bytes: number) => props.store.catalog().bytes(bytes);
  const date = (iso: string | null) => {
    const d = iso ? new Date(iso) : null;
    return d && !Number.isNaN(d.getTime()) ? props.store.catalog().date(d, { dateStyle: "long" }) : null;
  };

  const check = async () => {
    setState({ kind: "checking" });
    const r = await updateBridge.check();
    if (r.ok) setState(r.value ? { kind: "available", update: r.value } : { kind: "current" });
    else if (r.error === NOT_IN_ASTRA) setState({ kind: "idle" });
    else setState({ kind: "error", code: r.error });
  };
  const install = async (update: UpdateAvailable) => {
    setState({ kind: "installing", update, progress: null });
    // On success ASTRA restarts (on Windows its installer takes over) and
    // this window goes with it.
    const r = await updateBridge.install();
    if (!r.ok) setState({ kind: "error", code: r.error, update });
  };

  const progressText = (p: UpdateProgress | null) => {
    if (!p) return t("preparing");
    if (p.kind === "installing") return t("installing");
    return p.total ? t("downloadingOf", { done: size(p.done), total: size(p.total) }) : t("downloading", { done: size(p.done) });
  };
  const fraction = (p: UpdateProgress | null) => (p?.kind === "downloading" && p.total ? Math.min(1, p.done / p.total) : p?.kind === "installing" ? 1 : 0);

  return (
    <Page title={t("title")} subtitle={t("subtitle")}>
      <Group note={info().configured ? t("signedNote") : undefined}>
        <Row label={t("current")} description={info().current.includes("-") ? `ASTRA ${info().current} · ${t("beta")}` : `ASTRA ${info().current}`}>
          <Show when={info().configured && info().supported}>
            <Button kind="primary" disabled={state().kind === "checking" || state().kind === "installing"} onClick={() => void check()}>
              {state().kind === "checking" ? t("checking") : t("checkButton")}
            </Button>
          </Show>
        </Row>
        <Show when={!info().configured}>
          <div class="row-message">{t("notConfigured")}</div>
        </Show>
        <Show when={info().configured && !info().supported}>
          <div class="row-message">{t("unsupported")}</div>
        </Show>
        <Show when={state().kind === "current"}>
          <div class="row-message" data-kind="ok">
            {t("upToDate")}
          </div>
        </Show>
        <Show when={state().kind === "error" ? (state() as { code: string }).code : null}>
          {(code) => (
            <div class="row-message" data-kind="error" role="alert">
              {errorText(code())}
            </div>
          )}
        </Show>
      </Group>

      <Show
        when={(() => {
          const st = state();
          return st.kind === "available" || st.kind === "installing" || (st.kind === "error" && st.update) ? st : null;
        })()}
      >
        {(st) => {
          const update = () => (st() as { update: UpdateAvailable }).update;
          const installing = () => st().kind === "installing";
          return (
            <Group title={t("available", { version: update().version })} note={s().platform?.os === "linux" ? undefined : t("windowsNote")}>
              <Show when={date(update().date)}>{(d) => <div class="row-message">{t("published", { date: d() })}</div>}</Show>
              <Show when={update().notes}>
                {(notes) => (
                  <div class="howto update-notes">
                    <p>{notes()}</p>
                  </div>
                )}
              </Show>
              <Show
                when={installing()}
                fallback={
                  <div class="row row-actions">
                    <Button kind="primary" onClick={() => void install(update())}>
                      {t("install")}
                    </Button>
                  </div>
                }
              >
                <div class="update-progress" role="status">
                  <div class="update-bar">
                    <span style={{ width: `${Math.round(fraction((st() as { progress: UpdateProgress | null }).progress) * 100)}%` }} />
                  </div>
                  <span>{progressText((st() as { progress: UpdateProgress | null }).progress)}</span>
                </div>
              </Show>
            </Group>
          );
        }}
      </Show>

      <Group>
        <Row label={t("auto")} description={info().configured ? t("autoHint", { host: info().host ?? "" }) : t("autoOff")} disabled={!info().configured || !info().supported}>
          <Toggle
            label={t("auto")}
            checked={s().general.checkUpdates}
            disabled={!info().configured || !info().supported}
            onChange={(v) => void props.store.update("general", { checkUpdates: v })}
          />
        </Row>
        <Reveal when={s().general.checkUpdates && info().configured && info().supported}>
          <Row label={t("autoInstall")} description={t("autoInstallHint")}>
            <Toggle
              label={t("autoInstall")}
              checked={s().general.autoUpdate !== false}
              onChange={(v) => void props.store.update("general", { autoUpdate: v })}
            />
          </Row>
        </Reveal>
        <Row label={t("releases")} description={t("releasesHint")}>
          <Button onClick={() => void aboutBridge.openUrl(RELEASES)}>{t("open")}</Button>
        </Row>
      </Group>
    </Page>
  );
}
