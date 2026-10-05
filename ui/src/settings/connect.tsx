// Connecting an AI or a service with fewer steps (ADR 0012): make a key on its
// official page and have the copied key recognised when you come back, use
// one this PC already has (an environment variable, the GitHub CLI), or — for
// OpenRouter — just sign in. Keys never pass through this page: Rust reads,
// checks and stores them, and answers with a masked hint ("sk-ant-…a1b2").

import { createSignal, For, onCleanup, onMount, Show, type Accessor, type JSX } from "solid-js";
import { NOT_IN_ASTRA, settingsBridge, type AccountId, type ConnectFound } from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { Button, Group } from "./controls";
import { CONNECT_ERRORS } from "./meta";
import type { SettingsStore } from "./store";


/** What this PC has, asked once per page. */
export function useFound(): Accessor<ConnectFound | null> {
  const [found, setFound] = createSignal<ConnectFound | null>(null);
  onMount(() => {
    void settingsBridge.connectDetect().then((r) => r.ok && setFound(r.value));
  });
  return found;
}

function words(store: SettingsStore) {
  return (k: string, a?: Args) => store.catalog().t(`settings.connect.${k}`, a);
}

function explain(store: SettingsStore, code: string, name: string): string | null {
  if (code === NOT_IN_ASTRA || code === "cancelled") return null;
  const t = words(store);
  return (CONNECT_ERRORS as readonly string[]).includes(code) ? t(`error.${code}`, { name }) : store.describe(code);
}

/**
 * The ways to connect one account that has no key yet: make one (and have it
 * recognised once copied), paste the copied one, use the GitHub CLI's
 * session, or sign in (OpenRouter).
 */
export function ConnectRow(props: {
  store: SettingsStore;
  account: AccountId;
  name: string;
  found: Accessor<ConnectFound | null>;
  onConnected: () => Promise<void>;
}): JSX.Element {
  const t = words(props.store);
  const [waiting, setWaiting] = createSignal(false);
  const [copied, setCopied] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [signingIn, setSigningIn] = createSignal(false);
  const [note, setNote] = createSignal<{ kind: "ok" | "error"; text: string } | null>(null);

  const clipboard = () => props.found()?.clipboard ?? false;
  const env = () => props.found()?.env.find((e) => e.account === props.account);
  const gh = () => props.account === "github" && !!props.found()?.gh;
  // n8n is self-hosted and its keys have no telltale prefix: no page, no clipboard.
  const page = props.account !== "n8n";
  const pasteable = () => page && clipboard();

  const fail = (code: string) => {
    const text = explain(props.store, code, props.name);
    setNote(text ? { kind: "error", text } : null);
  };
  const done = async (hint: string) => {
    setNote({ kind: "ok", text: t("done", { hint }) });
    setCopied(null);
    setWaiting(false);
    await props.onConnected();
  };
  const take = async (source: "clipboard" | "env" | "gh") => {
    setBusy(true);
    setNote(null);
    const r = await settingsBridge.connectImport(props.account, source);
    setBusy(false);
    if (r.ok) await done(r.value);
    else fail(r.error);
  };

  // Back from the browser with the key copied: offer it (only after "Make a key").
  const look = async () => {
    if (!waiting() || !pasteable()) return;
    const r = await settingsBridge.connectClipboard(props.account);
    if (r.ok && r.value) setCopied(r.value);
  };
  onMount(() => {
    const onFocus = () => void look();
    window.addEventListener("focus", onFocus);
    onCleanup(() => window.removeEventListener("focus", onFocus));
  });

  const make = async () => {
    setNote(null);
    const r = await settingsBridge.connectOpen(props.account);
    if (r.ok) setWaiting(true);
    else fail(r.error);
  };
  const signIn = async () => {
    setSigningIn(true);
    setNote(null);
    const r = await settingsBridge.connectOpenrouter();
    setSigningIn(false);
    if (r.ok) await done(r.value);
    else fail(r.error);
  };

  return (
    <Show when={page || env() || gh()}>
    <div class="connect">
      <div class="connect-actions">
        <Show when={props.account === "openrouter"}>
          <Show
            when={!signingIn()}
            fallback={
              <>
                <span class="connect-wait">{t("signInWaiting")}</span>
                <Button onClick={() => void settingsBridge.connectCancel()}>{t("cancel")}</Button>
              </>
            }
          >
            <Button kind="primary" onClick={() => void signIn()}>
              {t("signIn", { name: props.name })}
            </Button>
          </Show>
        </Show>
        <Show when={page}>
          <Button onClick={() => void make()}>{t("make")} ↗</Button>
        </Show>
        <Show when={pasteable()}>
          <Button disabled={busy()} onClick={() => void take("clipboard")}>
            {t("paste")}
          </Button>
        </Show>
        <Show when={gh()}>
          <Button disabled={busy()} onClick={() => void take("gh")}>
            {t("gh")}
          </Button>
        </Show>
      </div>
      <Show when={env()}>
        {(e) => (
          <div class="connect-found">
            <span>{t("env", { var: e().var, hint: e().hint })}</span>
            <Button kind="primary" disabled={busy()} onClick={() => void take("env")}>
              {t("use")}
            </Button>
          </div>
        )}
      </Show>
      <Show when={copied()}>
        {(hint) => (
          <div class="connect-found">
            <span>{t("copied", { name: props.name, hint: hint() })}</span>
            <Button kind="primary" disabled={busy()} onClick={() => void take("clipboard")}>
              {t("save")}
            </Button>
          </div>
        )}
      </Show>
      <Show when={waiting() && !copied()}>
        <p class="connect-hint">
          {props.account === "github" ? `${t("githubHint")} ` : ""}
          {pasteable() ? t("makeHint") : t("makeHintPaste")}
        </p>
      </Show>
      <Show when={note()}>
        {(n) => (
          <p class="connect-note" data-kind={n().kind}>
            {n().text}
          </p>
        )}
      </Show>
    </div>
    </Show>
  );
}

/** One thing this PC already has, ready to use with a click. */
export interface FoundItem {
  key: string;
  text: string;
  use: () => Promise<string | null>;
}

/** "On this PC": keys in environment variables, the GitHub CLI, local AIs running. */
export function FoundOnThisPc(props: { store: SettingsStore; items: FoundItem[] }): JSX.Element {
  const t = words(props.store);
  const [busy, setBusy] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  return (
    <Show when={props.items.length > 0}>
      <Group title={t("foundTitle")} note={t("foundNote")}>
        <For each={props.items}>
          {(item) => (
            <div class="connect-found connect-found-row">
              <span>{item.text}</span>
              <Button
                kind="primary"
                disabled={busy() !== null}
                onClick={async () => {
                  setBusy(item.key);
                  setError(await item.use());
                  setBusy(null);
                }}
              >
                {t("use")}
              </Button>
            </div>
          )}
        </For>
        <Show when={error()}>
          <p class="connect-note" data-kind="error">
            {error()}
          </p>
        </Show>
      </Group>
    </Show>
  );
}

/** Takes an account's key from where it was found; the error in words, or null. */
export async function importFound(store: SettingsStore, account: AccountId, name: string, source: "env" | "gh"): Promise<string | null> {
  const r = await settingsBridge.connectImport(account, source);
  return r.ok ? null : explain(store, r.error, name);
}
