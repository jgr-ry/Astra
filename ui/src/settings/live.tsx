// Settings › Integraciones › "En vivo en la isla": connect GitHub, Vercel,
// Stripe and Cal.com and choose what the island shows of each.
//
// "Conectar" is the way in: it opens the page where the key is made
// (GitHub's already filled in), shows two or three short steps and a field
// to paste the key. Rust checks the key with the platform, stores it in the
// system's credential store and answers with who it is: keys never come back
// to this page. Signing in with OAuth stays, tucked under "Avanzado", for
// whoever registers their own apps (ASTRA ships no client IDs yet).

import { createResource, createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import {
  DEFAULT_LIVE,
  IS_TAURI,
  NOT_IN_ASTRA,
  liveBridge,
  on,
  settingsBridge,
  type LiveAuthEvent,
  type LiveConfig,
  type LiveProviderId,
  type LiveStatus,
  type SignInStart,
} from "../shared/bridge";
import { followRepo, followWorkflow, repoFollowed, workflowFollowed } from "../state/live";
import { Button, Group, Row, SecretField, Toggle } from "./controls";
import { LIVE_STEPS } from "./meta";
import type { SettingsStore } from "./store";

type P = { store: SettingsStore };
type Words = (k: string, a?: Record<string, string | number>) => string;

/** The four, in the order shown, with the switch each one has and how many
 *  steps "Conectar" shows. */
export const LIVE: { id: LiveProviderId; name: string; switch: "ci" | "deploy" | "stripe" | "cal"; steps: number }[] = [
  { id: "github", name: "GitHub", switch: "ci", steps: LIVE_STEPS.github },
  { id: "vercel", name: "Vercel", switch: "deploy", steps: LIVE_STEPS.vercel },
  { id: "stripe", name: "Stripe", switch: "stripe", steps: LIVE_STEPS.stripe },
  { id: "calcom", name: "Cal.com", switch: "cal", steps: LIVE_STEPS.calcom },
];

/** What the browser preview shows: GitHub connected; `?signin=github` shows
 *  its sign-in code waiting instead, `?connect=<id>` that one's steps open. */
function demoStatus(): LiveStatus[] {
  const signingIn = new URLSearchParams(location.search).has("signin");
  const base = { account: null, keyHint: null, testMode: false, flow: "browser" as const, hasClientId: false, builtInClientId: false, needsSecret: false, hasSecret: false, signedIn: false };
  return [
    signingIn
      ? { ...base, provider: "github", flow: "device", hasClientId: true }
      : { ...base, provider: "github", flow: "device", signedIn: true, account: "jgr-ry", keyHint: "ghp_…7Qx2" },
    { ...base, provider: "vercel" },
    { ...base, provider: "stripe", needsSecret: true },
    { ...base, provider: "calcom" },
  ];
}

const DEMO_REPOS = [
  { fullName: "jgr-ry/Astra", private: true },
  { fullName: "jgr-ry/Cal-Miguelon-WEB", private: false },
  { fullName: "jgr-ry/JGR_scripts", private: false },
];

export function LiveGroups(props: P): JSX.Element {
  const t: Words = (k, a) => props.store.catalog().t(`settings.integrations.live.${k}`, a);
  const s = () => props.store.snap()!;
  const live = (): LiveConfig => ({ ...DEFAULT_LIVE, ...(s().integrations.live ?? {}) });
  const setLive = (patch: Partial<LiveConfig>) => void props.store.update("integrations", { live: { ...live(), ...patch } });
  const [status, { refetch }] = createResource(async () => (IS_TAURI ? ((await liveBridge.status()) ?? []) : demoStatus()));
  const of = (id: LiveProviderId) => status()?.find((x) => x.provider === id);
  const query = new URLSearchParams(location.search);
  const demoCode = !IS_TAURI && query.get("signin");
  const [pending, setPending] = createSignal<{ id: LiveProviderId; start: SignInStart } | null>(
    demoCode ? { id: "github", start: { flow: "device", userCode: "WDJB-MJHT", verificationUri: "https://github.com/login/device", expiresInS: 900 } } : null,
  );
  /** Whose "Conectar" steps are open (one at a time). */
  const [connecting, setConnecting] = createSignal<LiveProviderId | null>(!IS_TAURI ? (LIVE.find((p) => p.id === query.get("connect"))?.id ?? null) : null);
  const [error, setError] = createSignal<{ id: LiveProviderId; text: string } | null>(null);
  const reason = (r: string, id: LiveProviderId) =>
    props.store.catalog().has(`settings.integrations.live.error.${r}`) ? t(`error.${r}`, { what: t(`need.${id}`) }) : t("error.other", { reason: r });

  const unlisten = on<LiveAuthEvent>("astra://live-auth", (e) => {
    if (pending()?.id === e.provider) setPending(null);
    if (e.state === "failed" && e.reason && e.reason !== "cancelled") setError({ id: e.provider, text: reason(e.reason, e.provider) });
    else setError(null);
    void refetch();
    void props.store.refresh();
  });
  onCleanup(() => {
    void unlisten.then((f) => f());
    if (pending()) void liveBridge.cancel();
  });

  const connect = async (id: LiveProviderId) => {
    setError(null);
    setConnecting(id);
    const r = await liveBridge.keyOpen(id);
    if (!r.ok && r.error !== NOT_IN_ASTRA) setError({ id, text: reason(r.error, id) });
  };
  const connected = async (id: LiveProviderId) => {
    setConnecting(null);
    setError(null);
    await refetch();
    await props.store.refresh();
    // Connected to see it on the island: its switch goes on.
    const p = LIVE.find((x) => x.id === id)!;
    if (!live()[p.switch]) setLive({ [p.switch]: true } as Partial<LiveConfig>);
  };
  const signIn = async (id: LiveProviderId) => {
    setError(null);
    setConnecting(null);
    const r = await liveBridge.signIn(id);
    if (r.ok) setPending({ id, start: r.value });
    else if (r.error !== NOT_IN_ASTRA) setError({ id, text: reason(r.error, id) });
  };
  const disconnect = async (id: LiveProviderId) => {
    const r = await liveBridge.signOut(id);
    if (!r.ok && r.error !== NOT_IN_ASTRA) setError({ id, text: props.store.describe(r.error) });
    const p = LIVE.find((x) => x.id === id)!;
    if (live()[p.switch]) setLive({ [p.switch]: false } as Partial<LiveConfig>);
    await refetch();
    await props.store.refresh();
  };
  const cancel = () => {
    setPending(null);
    void liveBridge.cancel();
  };

  return (
    <>
      <Group title={t("title")} note={t("note")}>
        <Row label={t("intro")} description={t("introHint")} info={t("introInfo")} />
      </Group>
      <For each={LIVE}>
        {(p) => {
          const st = () => of(p.id);
          const signedIn = () => st()?.signedIn ?? false;
          const waiting = () => (pending()?.id === p.id ? pending()!.start : null);
          // "Iniciar sesión" only where it can work: a client ID (and Stripe's app key).
          const canSignIn = () => !!st()?.hasClientId && !(st()?.needsSecret && !st()?.hasSecret);
          const statusText = () => {
            if (!signedIn()) return t("notConnected");
            const who = st()?.account ? t("connectedAs", { who: st()!.account! }) : t("connected");
            return st()?.testMode ? `${who} · ${t("testMode")}` : who;
          };
          return (
            <Group>
              <Row label={t(`name.${p.id}`)} description={t(`about.${p.id}`)}>
                <span class="status" data-state={signedIn() ? "on" : "off"}>
                  {statusText()}
                </span>
                <span class="row-gap" />
                <Toggle label={t(`show.${p.id}`)} checked={signedIn() && live()[p.switch]} disabled={!signedIn()} onChange={(v) => setLive({ [p.switch]: v } as Partial<LiveConfig>)} />
              </Row>
              <Show when={error()?.id === p.id}>
                <div class="banner" data-kind="error" role="alert">
                  {error()!.text}
                </div>
              </Show>
              <Show
                when={waiting()}
                fallback={
                  <Show
                    when={signedIn()}
                    fallback={
                      <Show
                        when={connecting() === p.id}
                        fallback={
                          <div class="row live-actions">
                            <Button kind="primary" onClick={() => void connect(p.id)}>
                              {t("connect")}
                            </Button>
                            <Show when={canSignIn()}>
                              <Button onClick={() => void signIn(p.id)}>{t("signIn", { name: p.name })}</Button>
                            </Show>
                          </div>
                        }
                      >
                        <KeySteps
                          store={props.store}
                          id={p.id}
                          name={p.name}
                          steps={p.steps}
                          t={t}
                          reason={(r) => reason(r, p.id)}
                          onReopen={() => void liveBridge.keyOpen(p.id)}
                          onCancel={() => {
                            setConnecting(null);
                            setError(null);
                          }}
                          onConnected={() => connected(p.id)}
                        />
                      </Show>
                    }
                  >
                    <div class="row live-actions live-connected">
                      <Show when={st()?.keyHint}>
                        <span class="live-hint live-key-hint">{t("keyLabel", { hint: st()!.keyHint! })}</span>
                      </Show>
                      <span class="live-spacer" />
                      <Button onClick={() => void disconnect(p.id)}>{t("disconnect")}</Button>
                    </div>
                  </Show>
                }
              >
                {(w) => (
                  <Show
                    when={w().flow === "device" && w().userCode}
                    fallback={
                      <div class="row live-actions">
                        <span class="live-wait" aria-live="polite">
                          <i class="live-spinner" aria-hidden="true" />
                          {t("browserWaiting", { name: p.name })}
                        </span>
                        <Button onClick={cancel}>{t("cancel")}</Button>
                      </div>
                    }
                  >
                    {(code) => (
                      <div class="live-device">
                        <p class="live-device-step">{t("deviceStep")}</p>
                        <output class="live-code" aria-label={t("codeLabel")}>
                          {code()}
                        </output>
                        <div class="live-actions">
                          <Button kind="primary" onClick={() => void liveBridge.deviceOpen()}>
                            {t("copyOpen")}
                          </Button>
                          <Button onClick={cancel}>{t("cancel")}</Button>
                        </div>
                        <span class="live-wait" aria-live="polite">
                          <i class="live-spinner" aria-hidden="true" />
                          {t("deviceWaiting")}
                        </span>
                      </div>
                    )}
                  </Show>
                )}
              </Show>
              <Show when={p.id === "github" && signedIn() && live().ci}>
                <RepoPicker store={props.store} live={live()} setFollow={(follow) => setLive({ follow })} t={t} />
              </Show>
              {/* Signing in with OAuth: only for whoever registers their own app. */}
              <Show when={!signedIn() && !waiting()}>
                <details class="live-more">
                  <summary>{t("advanced")}</summary>
                  <p class="live-more-text">{t(st()?.builtInClientId ? "clientIdBuiltIn" : "advancedInfo")}</p>
                  <AdvancedField
                    placeholder={t("clientId")}
                    value={live().clientIds[p.id] ?? ""}
                    save={async (v) => {
                      const r = await liveBridge.advancedSet(p.id, "clientId", v);
                      if (!r.ok && r.error !== NOT_IN_ASTRA) setError({ id: p.id, text: reason(r.error, p.id) });
                      if (!IS_TAURI) setLive({ clientIds: { ...live().clientIds, [p.id]: v } });
                      await refetch();
                    }}
                    t={t}
                  />
                  <Show when={st()?.flow === "browser"}>
                    <p class="live-more-text">{t(p.id === "stripe" ? "secretInfoStripe" : "secretInfo")}</p>
                    <SecretField
                      t={(k) => props.store.catalog().t(`settings.${k}`)}
                      placeholder={t(p.id === "stripe" ? "secretStripe" : "secret")}
                      present={st()?.hasSecret ?? false}
                      onSave={async (v) => {
                        const r = await liveBridge.advancedSet(p.id, "secret", v);
                        if (!r.ok && r.error !== NOT_IN_ASTRA) setError({ id: p.id, text: reason(r.error, p.id) });
                        await refetch();
                      }}
                    />
                  </Show>
                </details>
              </Show>
            </Group>
          );
        }}
      </For>
    </>
  );
}

/**
 * "Conectar": the page is open in the browser; two or three short steps and
 * the field for the key. Coming back with a key of this platform copied, it
 * offers to use it (Rust reads the clipboard; the page sees only "ghp_…a1b2").
 */
function KeySteps(props: {
  store: SettingsStore;
  id: LiveProviderId;
  name: string;
  steps: number;
  t: Words;
  reason: (code: string) => string;
  onReopen: () => void;
  onCancel: () => void;
  onConnected: () => Promise<void>;
}): JSX.Element {
  const t = props.t;
  const [value, setValue] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string | null>(null);
  const [copied, setCopied] = createSignal<string | null>(null);
  let field: HTMLInputElement | undefined;

  const save = async (clipboard: boolean) => {
    if (busy() || (!clipboard && !value().trim())) return;
    setBusy(true);
    setProblem(null);
    const r = await liveBridge.keyConnect(props.id, clipboard ? "" : value(), clipboard);
    setBusy(false);
    if (r.ok) {
      setValue("");
      await props.onConnected();
    } else if (r.error !== NOT_IN_ASTRA) {
      setProblem(props.reason(r.error));
    }
  };

  // Back from the browser: is a key of this platform on the clipboard?
  const look = async () => {
    if (!IS_TAURI || busy()) return;
    const r = await settingsBridge.connectClipboard(props.id);
    setCopied(r.ok && r.value ? r.value : null);
  };
  onMount(() => {
    const onFocus = () => void look();
    window.addEventListener("focus", onFocus);
    onCleanup(() => window.removeEventListener("focus", onFocus));
    field?.focus({ preventScroll: true });
  });

  return (
    <div class="live-steps" aria-busy={busy()}>
      <ol class="live-step-list">
        <For each={Array.from({ length: props.steps }, (_, i) => i + 1)}>{(n) => <li>{t(`steps.${props.id}.${n}`)}</li>}</For>
      </ol>
      <Show when={copied()}>
        {(hint) => (
          <div class="live-copied">
            <span>{t("copiedKey", { hint: hint() })}</span>
            <Button kind="primary" disabled={busy()} onClick={() => void save(true)}>
              {t("useCopied")}
            </Button>
          </div>
        )}
      </Show>
      <div class="live-key-row">
        <input
          ref={field}
          class="field"
          type="password"
          autocomplete="off"
          spellcheck={false}
          aria-label={t(`paste.${props.id}`)}
          placeholder={t(`paste.${props.id}`)}
          value={value()}
          onInput={(e) => {
            setValue(e.currentTarget.value);
            setProblem(null);
          }}
          onKeyDown={(e) => e.key === "Enter" && void save(false)}
        />
        <Button kind="primary" disabled={busy() || !value().trim()} onClick={() => void save(false)}>
          {busy() ? t("checking") : t("save")}
        </Button>
      </div>
      <Show when={busy()}>
        <span class="live-wait" aria-live="polite">
          <i class="live-spinner" aria-hidden="true" />
          {t("checkingWith", { name: props.name })}
        </span>
      </Show>
      <Show when={problem()}>
        <p class="live-problem" role="alert">
          {problem()}
        </p>
      </Show>
      <div class="live-actions live-steps-foot">
        <Button kind="plain" onClick={props.onReopen}>
          {t("reopen", { name: props.name })} ↗
        </Button>
        <Show when={props.id === "github"}>
          <Button kind="plain" onClick={() => void liveBridge.keyOpen("github", true)}>
            {t("readOnly")} ↗
          </Button>
        </Show>
        <span class="live-spacer" />
        <Button kind="plain" onClick={props.onCancel}>
          {t("cancel")}
        </Button>
      </div>
      <Show when={props.id === "github"}>
        <p class="live-more-text live-steps-note">{t("readOnlyHint")}</p>
      </Show>
    </div>
  );
}

function AdvancedField(props: { placeholder: string; value: string; save: (v: string) => Promise<void>; t: (k: string) => string }): JSX.Element {
  const [value, setValue] = createSignal(props.value);
  return (
    <div class="row">
      <input class="field" type="text" autocomplete="off" spellcheck={false} placeholder={props.placeholder} value={value()} onInput={(e) => setValue(e.currentTarget.value)} />
      <Button kind="primary" disabled={value().trim() === props.value} onClick={() => void props.save(value().trim())}>
        {props.t("save")}
      </Button>
    </div>
  );
}

/** Which repositories (and, inside one, which workflows) GitHub Actions follows. */
function RepoPicker(props: P & { live: LiveConfig; setFollow: (f: string[]) => void; t: (k: string, a?: Record<string, string | number>) => string }): JSX.Element {
  const [repos, { refetch }] = createResource(async () => {
    if (!IS_TAURI) return { list: DEMO_REPOS, error: null as string | null };
    const r = await liveBridge.repos();
    return r.ok ? { list: r.value, error: null } : { list: [], error: r.error };
  });
  const [workflows, setWorkflows] = createSignal<Record<string, string[]>>(IS_TAURI ? {} : { "jgr-ry/Astra": ["CI", "Release"] });
  const loadWorkflows = async (repo: string) => {
    if (workflows()[repo] || !IS_TAURI) return;
    const r = await liveBridge.workflows(repo);
    if (r.ok) setWorkflows((w) => ({ ...w, [repo]: r.value }));
  };
  const follow = () => props.live.follow;
  return (
    <div class="live-repos">
      <div class="live-repos-head">
        <span>{props.t("repos", { count: new Set(follow().map((f) => f.split(":")[0])).size })}</span>
        <Button kind="plain" onClick={() => void refetch()}>
          {props.t("reload")}
        </Button>
      </div>
      <Show when={repos()?.error}>
        <p class="live-hint">{props.t("reposFailed")}</p>
      </Show>
      <ul class="live-repo-list" role="list">
        <For each={repos()?.list ?? []}>
          {(r) => {
            const on = () => repoFollowed(follow(), r.fullName);
            return (
              <li class="live-repo" data-on={on() ? "" : undefined}>
                <label class="live-check">
                  <input
                    type="checkbox"
                    checked={on()}
                    onChange={(e) => {
                      props.setFollow(followRepo(follow(), r.fullName, e.currentTarget.checked));
                      if (e.currentTarget.checked) void loadWorkflows(r.fullName);
                    }}
                  />
                  <span>{r.fullName}</span>
                  <Show when={r.private}>
                    <span class="live-private">{props.t("private")}</span>
                  </Show>
                </label>
                <Show when={on() && workflows()[r.fullName]?.length}>
                  <div class="live-workflows" role="group" aria-label={props.t("workflows")}>
                    <For each={workflows()[r.fullName]}>
                      {(w) => (
                        <button
                          type="button"
                          class="live-chip"
                          aria-pressed={workflowFollowed(follow(), r.fullName, w)}
                          onClick={() => props.setFollow(followWorkflow(follow(), r.fullName, w, !workflowFollowed(follow(), r.fullName, w), workflows()[r.fullName]))}
                        >
                          {w}
                        </button>
                      )}
                    </For>
                  </div>
                </Show>
                <Show when={on() && !workflows()[r.fullName]}>
                  <button type="button" class="live-chip live-chip-more" onClick={() => void loadWorkflows(r.fullName)}>
                    {props.t("pickWorkflows")}
                  </button>
                </Show>
              </li>
            );
          }}
        </For>
      </ul>
    </div>
  );
}
