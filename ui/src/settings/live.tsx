// Settings › Integraciones › "En vivo en la isla": sign in to GitHub,
// Vercel, Stripe and Cal.com, choose what the island shows of each, and,
// tucked away, a key instead of signing in ("Usar una clave") and the client
// IDs ("Avanzado"). Tokens never reach this page: Rust stores them.

import { createResource, createSignal, For, onCleanup, Show, type JSX } from "solid-js";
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
import type { SettingsStore } from "./store";

type P = { store: SettingsStore };

/** The four, in the order shown, with the switch each one has. */
export const LIVE: { id: LiveProviderId; name: string; switch: "ci" | "deploy" | "stripe" | "cal" }[] = [
  { id: "github", name: "GitHub", switch: "ci" },
  { id: "vercel", name: "Vercel", switch: "deploy" },
  { id: "stripe", name: "Stripe", switch: "stripe" },
  { id: "calcom", name: "Cal.com", switch: "cal" },
];

/** What the browser preview shows (`/settings.html?signin=github` adds a code waiting). */
function demoStatus(): LiveStatus[] {
  const signingIn = new URLSearchParams(location.search).has("signin");
  const base = { oauth: false, account: null, flow: "browser" as const, hasClientId: false, builtInClientId: false, needsSecret: false, hasSecret: false, signedIn: false };
  return [
    // `?signin=github`: GitHub waiting for its code (not signed in yet).
    signingIn ? { ...base, provider: "github", flow: "device", hasClientId: true } : { ...base, provider: "github", flow: "device", signedIn: true, oauth: true, account: "jgr-ry", hasClientId: true },
    { ...base, provider: "vercel", hasClientId: true },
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
  const t = (k: string, a?: Record<string, string | number>) => props.store.catalog().t(`settings.integrations.live.${k}`, a);
  const s = () => props.store.snap()!;
  const live = (): LiveConfig => ({ ...DEFAULT_LIVE, ...(s().integrations.live ?? {}) });
  const setLive = (patch: Partial<LiveConfig>) => void props.store.update("integrations", { live: { ...live(), ...patch } });
  const [status, { refetch }] = createResource(async () => (IS_TAURI ? ((await liveBridge.status()) ?? []) : demoStatus()));
  const of = (id: LiveProviderId) => status()?.find((x) => x.provider === id);
  const demoCode = !IS_TAURI && new URLSearchParams(location.search).get("signin");
  const [pending, setPending] = createSignal<{ id: LiveProviderId; start: SignInStart } | null>(
    demoCode ? { id: "github", start: { flow: "device", userCode: "WDJB-MJHT", verificationUri: "https://github.com/login/device", expiresInS: 900 } } : null,
  );
  const [error, setError] = createSignal<{ id: LiveProviderId; text: string } | null>(null);
  const reason = (r: string) => (props.store.catalog().has(`settings.integrations.live.error.${r}`) ? t(`error.${r}`) : t("error.other", { reason: r }));

  const unlisten = on<LiveAuthEvent>("astra://live-auth", (e) => {
    if (pending()?.id === e.provider) setPending(null);
    if (e.state === "failed" && e.reason && e.reason !== "cancelled") setError({ id: e.provider, text: reason(e.reason) });
    else setError(null);
    void refetch();
    void props.store.refresh();
  });
  onCleanup(() => {
    void unlisten.then((f) => f());
    if (pending()) void liveBridge.cancel();
  });

  const signIn = async (id: LiveProviderId) => {
    setError(null);
    const r = await liveBridge.signIn(id);
    if (r.ok) setPending({ id, start: r.value });
    else if (r.error !== NOT_IN_ASTRA) setError({ id, text: reason(r.error) });
  };
  const signOut = async (id: LiveProviderId) => {
    const r = await liveBridge.signOut(id);
    if (!r.ok && r.error !== NOT_IN_ASTRA) setError({ id, text: props.store.describe(r.error) });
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
          return (
            <Group>
              <Row label={t(`name.${p.id}`)} description={t(`about.${p.id}`)}>
                <span class="status" data-state={signedIn() ? "on" : "off"}>
                  {signedIn() ? (st()?.account ? t("signedInAs", { who: st()!.account! }) : st()?.oauth ? t("signedIn") : t("usingKey")) : t("signedOut")}
                </span>
                <span class="row-gap" />
                <Toggle label={t(`show.${p.id}`)} checked={live()[p.switch]} disabled={!signedIn()} onChange={(v) => setLive({ [p.switch]: v } as Partial<LiveConfig>)} />
              </Row>
              <Show when={error()?.id === p.id}>
                <div class="banner" data-kind="error">
                  {error()!.text}
                </div>
              </Show>
              <Show
                when={waiting()}
                fallback={
                  <div class="row live-actions">
                    <Show
                      when={signedIn()}
                      fallback={
                        <>
                          <Button kind="primary" disabled={!st()?.hasClientId || (st()?.needsSecret && !st()?.hasSecret)} onClick={() => void signIn(p.id)}>
                            {t("signIn", { name: p.name })}
                          </Button>
                          <Show when={st()?.needsSecret && !st()?.hasSecret}>
                            <span class="live-hint">{t(p.id === "stripe" ? "noSecretStripe" : "noSecret")}</span>
                          </Show>
                          <Show when={st() && !st()!.hasClientId && !(st()!.needsSecret && !st()!.hasSecret)}>
                            <span class="live-hint">{t("noClientId")}</span>
                          </Show>
                        </>
                      }
                    >
                      <Button kind="danger" onClick={() => void signOut(p.id)}>
                        {t("signOut")}
                      </Button>
                    </Show>
                  </div>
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
              {/* Stripe signs in only through a published app: its key comes first. */}
              <details class="live-more" open={p.id === "stripe" && !signedIn() && !st()?.hasSecret}>
                <summary>{t("useKey")}</summary>
                <p class="live-more-text">{t(`keyInfo.${p.id}`)}</p>
                <SecretField
                  t={(k) => props.store.catalog().t(`settings.${k}`)}
                  placeholder={props.store.catalog().t(`settings.integrations.keyHint.${p.id}`)}
                  present={s().integrationKeys[p.id] && !st()?.oauth}
                  onSave={async (v) => {
                    const r = await settingsBridge.integrationKeySet(p.id, v);
                    if (!r.ok && r.error !== NOT_IN_ASTRA) setError({ id: p.id, text: props.store.describe(r.error) });
                    await refetch();
                    await props.store.refresh();
                  }}
                />
              </details>
              <details class="live-more">
                <summary>{t("advanced")}</summary>
                <p class="live-more-text">{t(st()?.builtInClientId ? "clientIdBuiltIn" : "clientIdInfo")}</p>
                <AdvancedField
                  placeholder={t("clientId")}
                  value={live().clientIds[p.id] ?? ""}
                  save={async (v) => {
                    const r = await liveBridge.advancedSet(p.id, "clientId", v);
                    if (!r.ok && r.error !== NOT_IN_ASTRA) setError({ id: p.id, text: reason(r.error) });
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
                      if (!r.ok && r.error !== NOT_IN_ASTRA) setError({ id: p.id, text: reason(r.error) });
                      await refetch();
                    }}
                  />
                </Show>
              </details>
            </Group>
          );
        }}
      </For>
    </>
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
