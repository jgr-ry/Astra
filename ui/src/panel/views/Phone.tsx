// The phone in the drop (ADR 0015, LocalSend): an offer to Accept or Decline,
// a message, a transfer going on (either way) and how it ended, and the device
// picker when sending from the Files page. Nothing that arrives is opened.

import { createSignal, For, Match, Show, Switch, type JSX } from "solid-js";
import { chatBridge, phoneBridge, type PhoneActivity } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { PhoneStore } from "../../state/phone";
import type { ViewSpec } from "../Panel";
import "./phone.css";

/** Files listed in an offer before "and N more". */
const LISTED = 3;

export function phoneView(catalog: Catalog, store: PhoneStore, hooks: { seeFiles: () => void }): ViewSpec {
  return {
    id: "phone",
    get size() {
      const a = store.activity();
      if (store.picking() && !a) {
        const n = Math.max(1, store.devices()?.length ?? 1);
        return { width: 420, height: 124 + Math.min(4, n) * 44 };
      }
      switch (a?.state) {
        case "offer":
          return { width: 440, height: 142 + Math.min(LISTED, a.files.length) * 24 + (a.count > LISTED ? 20 : 0) };
        case "message":
          return { width: 440, height: 206 };
        default:
          return { width: 420, height: 138 };
      }
    },
    // An offer waits for an answer: the drop stays until it gets one.
    get pinned() {
      return store.activity()?.state === "offer";
    },
    render: () => <Phone catalog={catalog} store={store} hooks={hooks} />,
  };
}

const PHONE_ICON = "M8 2.5h8a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H8A1.5 1.5 0 0 1 6.5 20V4A1.5 1.5 0 0 1 8 2.5Zm2.5 16h3";

function Icon(): JSX.Element {
  return (
    <span class="ph-icon" aria-hidden="true">
      <svg viewBox="0 0 24 24">
        <path d={PHONE_ICON} />
      </svg>
    </span>
  );
}

/** A link alone (http/https): it can be opened. */
function linkOf(text: string): string | null {
  const t = text.trim();
  return /^https?:\/\/\S+$/i.test(t) ? t : null;
}

function Phone(props: { catalog: Catalog; store: PhoneStore; hooks: { seeFiles: () => void } }): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`phone.${k}`, a);
  const [note, setNote] = createSignal<string | null>(null);
  const pct = (done: number, total: number) => (total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0);
  const a = () => props.store.activity();
  const as = <S extends PhoneActivity["state"]>(s: S) => {
    const x = a();
    return x?.state === s ? (x as Extract<PhoneActivity, { state: S }>) : undefined;
  };

  return (
    <div class="ph">
      <Switch>
        <Match when={!a() && props.store.picking()}>
          <Picker catalog={c} store={props.store} />
        </Match>
        <Match when={as("offer")}>
          {(o) => (
            <>
              <div class="ph-head">
                <Icon />
                <div class="ph-text">
                  <span class="ph-title">{t("offer", { name: o().from, count: o().count })}</span>
                  <span class="ph-sub">{c.bytes(o().total)}</span>
                </div>
              </div>
              <div class="ph-files" role="list">
                <For each={o().files.slice(0, LISTED)}>
                  {(f) => (
                    <div class="ph-file" role="listitem">
                      <span class="ph-name" title={f.name}>
                        {f.name}
                      </span>
                      <span class="ph-size">{c.bytes(f.size)}</span>
                    </div>
                  )}
                </For>
                <Show when={o().count > LISTED}>
                  <div class="ph-more">{t("more", { count: o().count - LISTED })}</div>
                </Show>
              </div>
              <div class="ph-actions">
                <span class="ph-hint">{t("savedIn")}</span>
                <span class="ph-grow" />
                <button class="ph-btn" onClick={() => props.store.answer(false)}>
                  {t("decline")}
                </button>
                <button class="ph-btn ph-primary" onClick={() => props.store.answer(true)}>
                  {t("accept")}
                </button>
              </div>
            </>
          )}
        </Match>
        <Match when={as("message")}>
          {(m) => (
            <>
              <div class="ph-head">
                <Icon />
                <div class="ph-text">
                  <span class="ph-title">{t("message", { name: m().from })}</span>
                </div>
              </div>
              <div class="ph-message scrolls">{m().text}</div>
              <div class="ph-actions">
                <Show when={note()}>
                  <span class="ph-hint" role="status">
                    {note()}
                  </span>
                </Show>
                <span class="ph-grow" />
                <Show when={linkOf(m().text)}>
                  {(link) => (
                    <button class="ph-btn" onClick={() => void chatBridge.openLink(link())}>
                      {t("openLink")}
                    </button>
                  )}
                </Show>
                <button
                  class="ph-btn"
                  onClick={async () => {
                    const r = await phoneBridge.copy(m().id);
                    setNote(r.ok ? t("copied") : t("copyFailed"));
                  }}
                >
                  {t("copy")}
                </button>
                <button class="ph-btn" onClick={() => props.store.close()}>
                  {t("close")}
                </button>
              </div>
            </>
          )}
        </Match>
        <Match when={as("receiving")}>
          {(r) => (
            <Progress
              title={t("receiving", { name: r().from })}
              detail={t("ofFiles", { done: Math.min(r().done + 1, r().count), count: r().count })}
              bytes={`${c.bytes(r().bytes)} / ${c.bytes(r().total)}`}
              pct={pct(r().bytes, r().total)}
              cancel={t("cancel")}
              onCancel={() => props.store.close()}
            />
          )}
        </Match>
        <Match when={as("sending")}>
          {(s) => (
            <Show
              when={!s().waiting}
              fallback={
                <Progress
                  title={t("waiting", { name: s().to })}
                  detail={t("waitingHint")}
                  bytes=""
                  pct={null}
                  cancel={t("cancel")}
                  onCancel={() => props.store.close()}
                />
              }
            >
              <Progress
                title={t("sending", { name: s().to })}
                detail={t("ofFiles", { done: Math.min(s().done + 1, s().count), count: s().count })}
                bytes={`${c.bytes(s().bytes)} / ${c.bytes(s().total)}`}
                pct={pct(s().bytes, s().total)}
                cancel={t("cancel")}
                onCancel={() => props.store.close()}
              />
            </Show>
          )}
        </Match>
        <Match when={as("received")}>
          {(r) => (
            <Done
              title={t("received", { name: r().from, count: r().count })}
              detail={r().missed > 0 ? t("receivedMissed", { count: r().missed }) : t("receivedHint")}
              error={r().missed > 0}
            >
              <button class="ph-btn" onClick={() => void phoneBridge.reveal(r().path)}>
                {t("show")}
              </button>
              <button class="ph-btn" onClick={() => props.hooks.seeFiles()}>
                {t("seeFiles")}
              </button>
              <button class="ph-btn" onClick={() => props.store.close()}>
                {t("close")}
              </button>
            </Done>
          )}
        </Match>
        <Match when={as("sent")}>
          {(s) => (
            <Done title={s().count > 0 ? t("sent", { name: s().to, count: s().count }) : t("sentNothing", { name: s().to })} detail="">
              <button class="ph-btn" onClick={() => props.store.close()}>
                {t("close")}
              </button>
            </Done>
          )}
        </Match>
        <Match when={as("failed")}>
          {(f) => (
            <Done title={t(`failed.${f().reason}`, { name: f().to ?? "" })} detail={t(`failedHint.${f().reason}`)} error>
              <button class="ph-btn" onClick={() => props.store.close()}>
                {t("close")}
              </button>
            </Done>
          )}
        </Match>
      </Switch>
    </div>
  );
}

function Progress(props: { title: string; detail: string; bytes: string; pct: number | null; cancel: string; onCancel: () => void }): JSX.Element {
  return (
    <>
      <div class="ph-head">
        <Icon />
        <div class="ph-text">
          <span class="ph-title">{props.title}</span>
          <span class="ph-sub">{props.detail}</span>
        </div>
      </div>
      <div class="ph-bar" role="progressbar" aria-valuenow={props.pct ?? undefined} aria-valuemin={0} aria-valuemax={100} data-busy={props.pct === null ? "" : undefined}>
        <span style={{ width: `${props.pct ?? 30}%` }} />
      </div>
      <div class="ph-actions">
        <span class="ph-hint">{props.bytes}</span>
        <span class="ph-grow" />
        <button class="ph-btn" onClick={() => props.onCancel()}>
          {props.cancel}
        </button>
      </div>
    </>
  );
}

function Done(props: { title: string; detail: string; error?: boolean; children: JSX.Element }): JSX.Element {
  return (
    <>
      <div class="ph-head" data-error={props.error ? "" : undefined}>
        <Icon />
        <div class="ph-text">
          <span class="ph-title">{props.title}</span>
          <Show when={props.detail}>
            <span class="ph-sub">{props.detail}</span>
          </Show>
        </div>
      </div>
      <div class="ph-actions">
        <span class="ph-grow" />
        {props.children}
      </div>
    </>
  );
}

function Picker(props: { catalog: Catalog; store: PhoneStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`phone.${k}`, a);
  const [error, setError] = createSignal<string | null>(null);
  const count = () => props.store.picking()?.length ?? 0;
  return (
    <>
      <div class="ph-head">
        <Icon />
        <div class="ph-text">
          <span class="ph-title">{t("sendTitle", { count: count() })}</span>
          <span class="ph-sub">{props.store.payload().on ? t("sendHint") : t("offHint")}</span>
        </div>
      </div>
      <div class="ph-devices scrolls" role="list">
        <Show when={!props.store.searching()} fallback={<div class="ph-searching">{t("searching")}</div>}>
          <Show when={(props.store.devices()?.length ?? 0) > 0} fallback={<div class="ph-searching">{t("noDevices")}</div>}>
            <For each={props.store.devices() ?? []}>
              {(d) => (
                <button
                  class="ph-device"
                  role="listitem"
                  onClick={async () => {
                    setError(null);
                    const e = await props.store.send(d.id);
                    if (e) setError(t(`sendError.${["busy", "gone", "off"].includes(e) ? e : "other"}`));
                  }}
                >
                  <Icon />
                  <span class="ph-name">{d.name}</span>
                  <span class="ph-size">{d.model ?? ""}</span>
                </button>
              )}
            </For>
          </Show>
        </Show>
      </div>
      <div class="ph-actions">
        <Show when={error()}>
          <span class="ph-hint" role="status">
            {error()}
          </span>
        </Show>
        <span class="ph-grow" />
        <button class="ph-btn" disabled={props.store.searching() || !props.store.payload().on} onClick={() => void props.store.search()}>
          {t("searchAgain")}
        </button>
        <button class="ph-btn" onClick={() => props.store.close()}>
          {t("cancel")}
        </button>
      </div>
    </>
  );
}
