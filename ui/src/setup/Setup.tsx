// The first-run setup (ADR 0016): language (the one of Windows recommended),
// the notice (ADR 0017: what ASTRA does with your data, to accept before
// anything starts), drop or notch, what to use, start with Windows and theme,
// an AI to connect (optional), and how it works. Every choice is saved as it
// is made, through the same store as Settings; "Skip setup" leaves the rest as
// it is (once the notice is accepted).

import { createResource, createSignal, For, Match, Show, Switch, type JSX } from "solid-js";
import logoUrl from "../assets/astra-logo.svg";
import { AI_NAMES, isLocal } from "../shared/ai";
import {
  isFixedMode,
  IS_TAURI,
  notificationsBridge,
  settingsBridge,
  setupBridge,
  type AccountId,
  type AiProviderId,
  type FeatureId,
  type FeaturesConfig,
  type PlatformInfo,
  type SettingsSnapshot,
  type ThemePref,
} from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { linesOf } from "../shared/lines";
import { ConnectRow, useFound } from "../settings/connect";
import { Button, Group, Row, Segmented, Toggle } from "../settings/controls";
import type { SettingsStore } from "../settings/store";
import { ShapeChooser } from "../shared/ShapeChooser";

const STEPS = ["language", "consent", "shape", "features", "start", "ai", "done"] as const;
type Step = (typeof STEPS)[number];

/** The steps on show: while the notice waits, only it (and the language
 *  before it, on a new install); once accepted, the setup without it. */
export function stepsFor(state: { consentNeeded: boolean; done: boolean } | null | undefined): Step[] {
  if (state?.consentNeeded) return state.done ? ["consent"] : ["language", "consent"];
  return STEPS.filter((s) => s !== "consent");
}



/** What the setup offers to switch (the rest is in Settings › Features). */
/** What the setup offers, in groups (the rest is in Settings › Features). */
const OFFERED: { group: string; ids: FeatureId[] }[] = [
  { group: "basics", ids: ["media", "notifications", "screenshots", "downloads", "clipboard", "palette"] },
  { group: "ai", ids: ["chat", "agents", "dictation", "wakeWord", "screenLook"] },
  { group: "pc", ids: ["steam", "printer", "output", "record", "screenTime", "presentation"] },
  { group: "connections", ids: ["integrations", "phone", "airpods", "shortcuts", "remote", "smartHome"] },
];
/** Only on Windows (no Linux path yet): kept out of the setup elsewhere. */
const WINDOWS_ONLY: FeatureId[] = ["printer", "screenTime", "airpods", "record", "presentation"];
const AIS: AiProviderId[] = ["anthropic", "openai", "gemini", "openrouter", "ollama", "lmstudio"];

type P = { store: SettingsStore };

/** Can this system do it? A snapshot without `platform` is Windows (as in Settings). */
function can(snap: SettingsSnapshot, what: keyof Omit<PlatformInfo, "os" | "capture">): boolean {
  return snap.platform?.[what] ?? true;
}

function words(store: SettingsStore) {
  return {
    t: (k: string, a?: Args) => store.catalog().t(`setup.${k}`, a),
    st: (k: string, a?: Args) => store.catalog().t(`settings.${k}`, a),
  };
}

export function Setup(props: P): JSX.Element {
  const { t } = words(props.store);
  // Outside ASTRA (the browser preview) the setup runs as on a new install.
  const [state] = createResource(async () =>
    IS_TAURI ? await setupBridge.state() : { consentNeeded: new URLSearchParams(location.search).has("consent"), done: false, resume: null },
  );
  const steps = () => stepsFor(state());
  const [picked, setIndex] = createSignal<number | null>(null);
  // After the restart that follows the notice: on from where it was.
  const index = () => picked() ?? Math.max(0, steps().indexOf((state()?.resume ?? "") as Step));
  const step = (): Step => steps()[index()] ?? steps()[0];
  // Which way the next step comes in from (forward: from the right).
  const [dir, setDir] = createSignal<"forward" | "back">("forward");
  let main!: HTMLElement;
  const go = (to: number) => {
    const next = Math.max(0, Math.min(steps().length - 1, to));
    setDir(next < index() ? "back" : "forward");
    setIndex(next);
    // The button pressed may be gone (the footer differs on the last step, and
    // the step itself is new): the keyboard goes on from the new step's title
    // instead of from the top of the page.
    queueMicrotask(() => {
      const at = document.activeElement;
      if (!at || at === document.body || !at.isConnected) main?.querySelector<HTMLElement>(".setup-step h1")?.focus();
    });
  };
  const gated = () => state()?.consentNeeded === true;
  const [accepted, setAccepted] = createSignal(false);
  const [starting, setStarting] = createSignal(false);
  const [failed, setFailed] = createSignal<string | null>(null);
  const finish = (skipped: boolean) => {
    if (IS_TAURI) void setupBridge.finish(skipped);
    else go(0);
  };
  const accept = async () => {
    setStarting(true);
    setFailed(null);
    if (!IS_TAURI) return go(index() + 1);
    // Writing the acceptance down can fail (an antivirus guarding the
    // folder, a full disk): said so, with the button back, instead of
    // "Getting ready…" for ever and the notice again at the next start.
    const why = await setupBridge.consent();
    if (why !== null) {
      setStarting(false);
      setFailed(why);
    }
  };
  return (
    <Show when={!state.loading}>
      <div class="setup">
        <header class="setup-head">
          <span class="setup-brand">
            <img src={logoUrl} alt="" />
            ASTRA
          </span>
          <ol class="setup-dots" aria-label={t("step", { n: index() + 1, count: steps().length })}>
            <For each={steps()}>{(_, i) => <li data-on={i() <= index() ? "" : undefined} />}</For>
          </ol>
          <Show when={step() !== "done" && !gated()} fallback={<span />}>
            <button class="setup-skip" onClick={() => finish(true)}>
              {t("skip")}
            </button>
          </Show>
        </header>

        <main ref={main} class="setup-main" data-step={step()}>
          {/* Keyed by the step: a new element each time, so it slides in. */}
          <Show when={step()} keyed>
            {(now) => (
              <div class="setup-step" data-dir={dir()}>
                <Switch>
                  <Match when={now === "language"}>
                    <LanguageStep store={props.store} />
                  </Match>
                  <Match when={now === "consent"}>
                    <ConsentStep store={props.store} accepted={accepted()} onAccepted={setAccepted} />
                  </Match>
                  <Match when={now === "shape"}>
                    <ShapeStep store={props.store} />
                  </Match>
                  <Match when={now === "features"}>
                    <FeaturesStep store={props.store} />
                  </Match>
                  <Match when={now === "start"}>
                    <StartStep store={props.store} />
                  </Match>
                  <Match when={now === "ai"}>
                    <AiStep store={props.store} />
                  </Match>
                  <Match when={now === "done"}>
                    <DoneStep store={props.store} />
                  </Match>
                </Switch>
              </div>
            )}
          </Show>
        </main>

        <footer class="setup-foot">
          <span class="setup-count">{t("step", { n: index() + 1, count: steps().length })}</span>
          <span class="setup-grow" />
          <Show when={index() > 0 && !starting()}>
            <Button onClick={() => go(index() - 1)}>{t("back")}</Button>
          </Show>
          <Switch
            fallback={
              <Button kind="primary" onClick={() => go(index() + 1)}>
                {t("next")}
              </Button>
            }
          >
            <Match when={step() === "consent"}>
              <Show when={starting()} fallback={
                <>
                  <Show when={failed()}>{(why) => <span class="setup-error" role="alert">{t("consent.failed", { why: why() })}</span>}</Show>
                  <Button kind="primary" disabled={!accepted()} onClick={() => void accept()}>
                    {t("consent.continue")}
                  </Button>
                </>
              }>
                <span class="setup-count">{t("consent.starting")}</span>
              </Show>
            </Match>
            <Match when={step() === "done"}>
              <Button onClick={() => void settingsBridge.open()}>{t("done.settings")}</Button>
              <Button kind="primary" onClick={() => finish(false)}>
                {t("done.start")}
              </Button>
            </Match>
          </Switch>
        </footer>
      </div>
    </Show>
  );
}

/** What ASTRA does with your data, said plainly; nothing starts until it is
 *  accepted (closing the window instead closes ASTRA). */
function ConsentStep(props: P & { accepted: boolean; onAccepted: (v: boolean) => void }): JSX.Element {
  const { t } = words(props.store);
  const parts = ["does", "keeps", "leaves", "never"] as const;
  return (
    <>
      <Title title={t("consent.title")} subtitle={t("consent.subtitle")} />
      <div class="setup-scroll setup-consent" tabindex="0" aria-label={t("consent.title")}>
        <For each={parts}>
          {(part) => (
            <section class="setup-consent-part" data-part={part}>
              <h2>{t(`consent.${part}Title`)}</h2>
              <ul>
                <For each={linesOf(props.store.catalog(), `setup.consent.${part}`)}>{(line) => <li>{line}</li>}</For>
              </ul>
            </section>
          )}
        </For>
        <section class="setup-consent-part" data-part="beta">
          <h2>{t("consent.betaTitle")}</h2>
          <p>{t("consent.beta")}</p>
          <p class="setup-later">{t("consent.more")}</p>
        </section>
      </div>
      <label class="setup-accept">
        <input type="checkbox" checked={props.accepted} onChange={(e) => props.onAccepted(e.currentTarget.checked)} />
        <span>{t("consent.accept")}</span>
      </label>
      <p class="setup-later">{t("consent.decline")}</p>
    </>
  );
}

function Title(props: { title: string; subtitle: string }): JSX.Element {
  return (
    <div class="setup-title">
      <h1 tabindex="-1">{props.title}</h1>
      <p>{props.subtitle}</p>
    </div>
  );
}

const primary = (tag: string) => tag.split(/[-_]/)[0].toLowerCase();

function LanguageStep(props: P): JSX.Element {
  const { t } = words(props.store);
  const s = () => props.store.snap()!;
  const recommended = () => s().recommendedLanguage;
  // The language of Windows, in the language on show ("Deutsch" → "alemán").
  const windowsName = () => {
    const d = s().language.detected;
    if (!d) return null;
    try {
      return new Intl.DisplayNames([props.store.catalog().tag], { type: "language" }).of(d) ?? d;
    } catch {
      return d;
    }
  };
  // Windows in a language ASTRA does not have yet: said, and English recommended.
  const badge = () => {
    const d = s().language.detected;
    const name = windowsName();
    const have = !d || s().languages.some((l) => primary(l.tag) === primary(d));
    return !have && name ? t("language.recommendedOther", { name }) : t("language.recommended");
  };
  // The recommended one stays "Automatic" (it follows Windows); another is a choice.
  const choose = (tag: string) =>
    void props.store.update("general", { language: tag === recommended() ? { mode: "auto" } : { mode: "manual", tag } });
  return (
    <>
      <Title title={t("language.title")} subtitle={t("language.subtitle")} />
      <div class="setup-choices" role="radiogroup" aria-label={t("language.title")}>
        <For each={[...s().languages].sort((a, b) => Number(b.tag === recommended()) - Number(a.tag === recommended()))}>
          {(l) => (
            <button
              class="setup-choice"
              role="radio"
              aria-checked={s().language.tag === l.tag}
              data-on={s().language.tag === l.tag ? "" : undefined}
              onClick={() => choose(l.tag)}
            >
              <span class="setup-choice-name">{l.name}</span>
              <Show when={l.tag === recommended()}>
                <span class="setup-badge">{badge()}</span>
              </Show>
            </button>
          )}
        </For>
      </div>
    </>
  );
}

function ShapeStep(props: P): JSX.Element {
  const { t, st } = words(props.store);
  const s = () => props.store.snap()!;
  const drop = () => can(s(), "drop");
  const mode = () => (drop() ? s().general.displayMode : "notch");
  return (
    <>
      <Title title={t("shape.title")} subtitle={drop() ? t("shape.subtitle") : st("platform.notchOnly")} />
      {/* Scrolls on a small screen or with a large text size instead of covering the buttons. */}
      <div class="setup-scroll">
        <ShapeChooser
          value={mode()}
          onChange={(displayMode) => void props.store.update("general", { displayMode })}
          dropAvailable={drop()}
          name={(m) => t(`shape.${m}`)}
          text={(m) => t(`shape.${m}Text`)}
          groupLabel={t("shape.title")}
          reduced={s().motion.preset === "reduced" || (s().motion.followSystem && s().systemReducedMotion)}
        />
      </div>
    </>
  );
}

function FeaturesStep(props: P): JSX.Element {
  const { t, st } = words(props.store);
  const s = () => props.store.snap()!;
  const windows = () => (s().platform?.os ?? "windows") === "windows";
  const offeredIn = (ids: FeatureId[]) =>
    ids.filter(
      (id) =>
        (id !== "notifications" || can(s(), "notifications")) &&
        (id !== "clipboard" || can(s(), "clipboard")) &&
        (id !== "record" || s().platform?.record !== false) &&
        (windows() || !WINDOWS_ONLY.includes(id)),
    );
  const set = (id: FeatureId, on: boolean) => {
    void props.store.update("features", { [id]: on } as Partial<FeaturesConfig>);
    // Windows asks the user once before ASTRA may read notifications.
    if (id === "notifications" && on) void notificationsBridge.requestAccess();
  };
  const p = () => s().personality;
  return (
    <>
      <Title title={t("features.title")} subtitle={t("features.subtitle")} />
      <div class="setup-scroll">
        <For each={OFFERED}>
          {(g) => (
            <Show when={offeredIn(g.ids).length}>
              <Group title={t(`features.group.${g.group}`)}>
                <For each={offeredIn(g.ids)}>
                  {(id) => (
                    <Row
                      label={st(`features.${id}`)}
                      description={st(`features.${id}Hint`)}
                      info={props.store.catalog().has(`settings.features.${id}Info`) ? st(`features.${id}Info`) : undefined}
                    >
                      <Toggle label={st(`features.${id}`)} checked={s().features[id]} onChange={(v) => set(id, v)} />
                    </Row>
                  )}
                </For>
              </Group>
            </Show>
          )}
        </For>
        <Show when={p()}>
          <Group title={t("features.group.personality")}>
            <Row label={st("personality.mascot")} description={t("features.orbHint")}>
              <Toggle label={st("personality.mascot")} checked={p()!.mascot} onChange={(v) => void props.store.update("personality", { mascot: v })} />
            </Row>
            <Row label={st("personality.modes")} description={t("features.modesHint")}>
              <Toggle label={st("personality.modes")} checked={p()!.modes} onChange={(v) => void props.store.update("personality", { modes: v })} />
            </Row>
            <Row label={st("personality.achievements")} description={t("features.achievementsHint")}>
              <Toggle
                label={st("personality.achievements")}
                checked={p()!.achievements}
                onChange={(v) => void props.store.update("personality", { achievements: v })}
              />
            </Row>
          </Group>
        </Show>
      </div>
    </>
  );
}

function StartStep(props: P): JSX.Element {
  const { t, st } = words(props.store);
  const s = () => props.store.snap()!;
  return (
    <>
      <Title title={t("start.title")} subtitle={t("start.subtitle")} />
      <Group>
        <Row label={st("general.autostart")} description={`${t("start.recommended")} · ${st("general.autostartHint")}`}>
          <Toggle label={st("general.autostart")} checked={s().autostart} onChange={(v) => void props.store.setAutostart(v)} />
        </Row>
        <Row label={st("appearance.theme")} description={st("appearance.themeHint")}>
          <Segmented<ThemePref>
            label={st("appearance.theme")}
            value={s().appearance.theme}
            options={[
              { value: "system", label: st("appearance.system") },
              { value: "light", label: st("appearance.light") },
              { value: "dark", label: st("appearance.dark") },
            ]}
            onChange={(v) => void props.store.update("appearance", { theme: v })}
          />
        </Row>
      </Group>
    </>
  );
}

function AiStep(props: P): JSX.Element {
  const { t, st } = words(props.store);
  const s = () => props.store.snap()!;
  const found = useFound();
  const [picked, setPicked] = createSignal<AiProviderId>(s().ai.active);
  const [note, setNote] = createSignal<{ kind: "ok" | "error"; text: string } | null>(null);
  const [key, setKey] = createSignal("");
  const [local, setLocal] = createSignal<boolean | null>(null);
  const stored = (id: AiProviderId) => s().aiKeys[id] === true;
  const ready = (id: AiProviderId) => (isLocal(id) ? s().ai.providers.find((p) => p.id === id)?.enabled === true && local() !== false : stored(id));
  // The chat asks this one first.
  const use = (id: AiProviderId) =>
    props.store.update("ai", { active: id, providers: s().ai.providers.map((p) => (p.id === id ? { ...p, enabled: true } : p)) });
  const pick = (id: AiProviderId) => {
    setPicked(id);
    setNote(null);
    setKey("");
    setLocal(null);
  };
  const save = async () => {
    const id = picked();
    const value = key().trim();
    if (!value) return;
    const r = id === "anthropic" ? await settingsBridge.aiKeySet(value) : await settingsBridge.aiProviderKeySet(id, value);
    setKey("");
    if (r.ok) {
      await use(id);
      setNote({ kind: "ok", text: st("ai.saved") });
    } else setNote({ kind: "error", text: r.error === "invalid" ? st("ai.invalid") : props.store.describe(r.error) });
    await props.store.refresh();
  };
  const check = async () => {
    const r = await settingsBridge.aiModels(picked());
    setLocal(r.ok);
  };
  return (
    <>
      <Title title={t("ai.title")} subtitle={t("ai.subtitle")} />
      <div class="setup-scroll">
        <div class="setup-ais" role="radiogroup" aria-label={t("ai.title")}>
          <For each={AIS}>
            {(id) => (
              <button class="setup-ai" role="radio" aria-checked={picked() === id} data-on={picked() === id ? "" : undefined} onClick={() => pick(id)}>
                <span>{AI_NAMES[id]}</span>
                <Show when={!isLocal(id) && stored(id)}>
                  <span class="setup-ai-ok" aria-label={t("ai.connected")}>
                    ✓
                  </span>
                </Show>
              </button>
            )}
          </For>
        </div>
        <div class="setup-ai-panel">
          <p class="setup-ai-about">{st(`ai.about.${picked()}`)}</p>
          <Show
            when={!isLocal(picked())}
            fallback={
              <div class="setup-ai-row">
                <span class="setup-ai-state">
                  {local() === null ? t("ai.local", { name: AI_NAMES[picked()] }) : local() ? t("ai.localFound", { name: AI_NAMES[picked()] }) : t("ai.localMissing", { name: AI_NAMES[picked()] })}
                </span>
                <Show when={local()} fallback={<Button onClick={() => void check()}>{t("ai.check")}</Button>}>
                  <Show when={s().ai.active !== picked()} fallback={<span class="setup-ai-active">{t("ai.active")}</span>}>
                    <Button kind="primary" onClick={() => void use(picked())}>
                      {t("ai.use", { name: AI_NAMES[picked()] })}
                    </Button>
                  </Show>
                </Show>
              </div>
            }
          >
            <Show
              when={!stored(picked())}
              fallback={
                <div class="setup-ai-row">
                  <span class="setup-ai-state">✓ {t("ai.connected")}</span>
                  <Show when={s().ai.active !== picked()} fallback={<span class="setup-ai-active">{t("ai.active")}</span>}>
                    <Button kind="primary" onClick={() => void use(picked())}>
                      {t("ai.use", { name: AI_NAMES[picked()] })}
                    </Button>
                  </Show>
                </div>
              }
            >
              <ConnectRow
                store={props.store}
                account={picked() as AccountId}
                name={AI_NAMES[picked()]}
                found={found}
                onConnected={async () => {
                  await use(picked());
                  await props.store.refresh();
                }}
              />
              <div class="setup-ai-row">
                <input
                  class="field"
                  type="password"
                  autocomplete="off"
                  spellcheck={false}
                  placeholder={st(`ai.keyHint.${picked()}`)}
                  value={key()}
                  onInput={(e) => setKey(e.currentTarget.value)}
                  onKeyDown={(e) => e.key === "Enter" && void save()}
                />
                <Button kind="primary" disabled={!key().trim()} onClick={() => void save()}>
                  {st("ai.save")}
                </Button>
              </div>
            </Show>
          </Show>
          <Show when={note()}>
            {(n) => (
              <p class="connect-note" data-kind={n().kind}>
                {n().text}
              </p>
            )}
          </Show>
          <Show when={!ready(picked())}>
            <p class="setup-later">{t("ai.later")}</p>
          </Show>
        </div>
      </div>
    </>
  );
}

function DoneStep(props: P): JSX.Element {
  const { t, st } = words(props.store);
  const s = () => props.store.snap()!;
  const notch = () => !can(s(), "drop") || isFixedMode(s().general.displayMode);
  const how = () => (notch() ? [t("done.how.notch1"), st("drop.notchHow2")] : [st("drop.how1"), t("done.how.bubble2"), st("drop.how3")]);
  return (
    <div class="setup-done">
      <span class="setup-done-mark" aria-hidden="true">
        <svg viewBox="0 0 24 24">
          <path d="M5 12.5 10 17 19 7.5" />
        </svg>
      </span>
      <h1 tabindex="-1">{t("done.title")}</h1>
      <p class="setup-done-sub">{t("done.subtitle")}</p>
      <ul class="setup-how">
        <For each={how()}>{(line) => <li>{line}</li>}</For>
      </ul>
      <p class="setup-later">{t("done.note")}</p>
    </div>
  );
}
