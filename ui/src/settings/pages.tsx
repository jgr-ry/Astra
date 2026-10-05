// The pages of ASTRA Settings. Each one reads the snapshot and writes through
// the store; nothing here talks to Windows directly.

import { createResource, createSignal, For, onMount, Show, type JSX } from "solid-js";
import {
  backupBridge,
  clipboardBridge,
  IS_TAURI,
  settingsBridge,
  type BackupFile,
  type BackupSummary,
  type HookPreview,
  type MotionPreset,
  type ProviderId,
  type ThemePref,
} from "../shared/bridge";
import type { SettingsStore } from "./store";
import { Button, ComingSoon, Group, Page, Row, Segmented, Select, Toggle } from "./controls";

type P = { store: SettingsStore };

const tr = (p: P) => (k: string, a?: Record<string, string>) => p.store.catalog().t(`settings.${k}`, a);

export function GeneralPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const languageValue = () => {
    const l = s().general.language;
    return l.mode === "auto" ? "auto" : l.tag;
  };
  const systemName = () => s().languages.find((l) => l.tag === (s().language.detected ?? ""))?.name ?? s().language.detected ?? "—";
  return (
    <Page title={t("general.title")}>
      <Group>
        <Row label={t("general.language")} description={t("general.languageHint")}>
          <Select
            label={t("general.language")}
            value={languageValue()}
            options={[
              { value: "auto", label: t("general.languageAuto", { name: systemName() }) },
              ...s().languages.map((l) => ({ value: l.tag, label: l.name })),
            ]}
            onChange={(v) => void props.store.update("general", { language: v === "auto" ? { mode: "auto" } : { mode: "manual", tag: v } })}
          />
        </Row>
        <Row label={t("general.autostart")} description={t("general.autostartHint")}>
          <Toggle label={t("general.autostart")} checked={s().autostart} onChange={(v) => void props.store.setAutostart(v)} />
        </Row>
      </Group>
      <Group>
        <Row label={t("general.dnd")} description={t("general.dndHint")}>
          <Toggle label={t("general.dnd")} checked={s().general.doNotDisturb} onChange={(v) => void props.store.update("general", { doNotDisturb: v })} />
        </Row>
        <Row label={t("general.fullscreen")} description={t("general.fullscreenHint")}>
          <Toggle
            label={t("general.fullscreen")}
            checked={s().general.hideInFullscreen}
            onChange={(v) => void props.store.update("general", { hideInFullscreen: v })}
          />
        </Row>
      </Group>
    </Page>
  );
}

export function AppearancePage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("appearance.title")}>
      <Group note={t("appearance.dropNote")}>
        <Row label={t("appearance.theme")} description={t("appearance.themeHint")}>
          <Segmented<ThemePref>
            label={t("appearance.theme")}
            value={s().appearance.theme}
            options={[
              { value: "system", label: t("appearance.system") },
              { value: "light", label: t("appearance.light") },
              { value: "dark", label: t("appearance.dark") },
            ]}
            onChange={(v) => void props.store.update("appearance", { theme: v })}
          />
        </Row>
      </Group>
    </Page>
  );
}

export function MotionPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("motion.title")} subtitle={t("motion.subtitle")}>
      <Group note={t(`motion.note.${s().motion.preset}`)}>
        <Row label={t("motion.preset")}>
          <Segmented<MotionPreset>
            label={t("motion.preset")}
            value={s().motion.preset}
            options={[
              { value: "full", label: t("motion.full") },
              { value: "balanced", label: t("motion.balanced") },
              { value: "minimal", label: t("motion.minimal") },
              { value: "reduced", label: t("motion.reduced") },
            ]}
            onChange={(v) => void props.store.update("motion", { preset: v })}
          />
        </Row>
      </Group>
      <Group>
        <Row label={t("motion.followSystem")} description={s().systemReducedMotion ? t("motion.systemOff") : t("motion.systemOn")}>
          <Toggle
            label={t("motion.followSystem")}
            checked={s().motion.followSystem}
            onChange={(v) => void props.store.update("motion", { followSystem: v })}
          />
        </Row>
      </Group>
    </Page>
  );
}

export function DropPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("drop.title")} subtitle={t("drop.subtitle")}>
      <Group>
        <Row label={t("drop.mode")}>
          <Segmented
            label={t("drop.mode")}
            value={s().general.displayMode}
            options={[
              { value: "bubble", label: t("drop.bubble") },
              { value: "notch", label: t("drop.notch") },
            ]}
            onChange={(v) => void props.store.update("general", { displayMode: v })}
          />
        </Row>
      </Group>
      <Group title={t("drop.howTitle")}>
        <Show
          when={s().general.displayMode === "notch"}
          fallback={
            <div class="howto">
              <p>{t("drop.how1")}</p>
              <p>{t("drop.how2")}</p>
              <p>{t("drop.how3")}</p>
            </div>
          }
        >
          <div class="howto">
            <p>{t("drop.notchHow1")}</p>
            <p>{t("drop.notchHow2")}</p>
            <p>{t("drop.how3")}</p>
          </div>
        </Show>
      </Group>
    </Page>
  );
}

export function NotificationsPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("notifications.title")}>
      <Group note={t("notifications.approvalNote")}>
        <Row label={t("notifications.agentFinished")} description={t("notifications.agentFinishedHint")}>
          <Toggle
            label={t("notifications.agentFinished")}
            checked={s().general.announceAgentFinished}
            onChange={(v) => void props.store.update("general", { announceAgentFinished: v })}
          />
        </Row>
      </Group>
    </Page>
  );
}

export function MediaPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("media.title")}>
      <Group note={t("media.note")}>
        <Row label={t("media.show")} description={t("media.showHint")}>
          <Toggle label={t("media.show")} checked={s().general.showMedia} onChange={(v) => void props.store.update("general", { showMedia: v })} />
        </Row>
      </Group>
    </Page>
  );
}

export function ClaudeCodePage(props: P): JSX.Element {
  const t = tr(props);
  const [status, { refetch }] = createResource(async () => {
    if (!IS_TAURI) return null;
    const r = await settingsBridge.hooksStatus();
    return r.ok ? r.value : null;
  });
  const [preview, setPreview] = createSignal<HookPreview | null>(null);
  const [message, setMessage] = createSignal<{ kind: "ok" | "error"; text: string } | null>(null);
  const [busy, setBusy] = createSignal(false);

  const plan = async (install: boolean) => {
    setMessage(null);
    const r = await settingsBridge.hooksPreview(install);
    if (r.ok) setPreview(r.value);
    else setMessage({ kind: "error", text: r.error });
  };

  const apply = async () => {
    const p = preview();
    if (!p) return;
    setBusy(true);
    const r = await settingsBridge.hooksApply(p.install, p.fingerprint);
    setBusy(false);
    setPreview(null);
    if (r.ok) setMessage({ kind: "ok", text: r.value ? t("claude.doneBackup", { path: r.value }) : t("claude.done") });
    else setMessage({ kind: "error", text: r.error === "changed" ? t("claude.changed") : r.error });
    void refetch();
  };

  const state = () => {
    const st = status();
    if (!st) return "unknown";
    if (st.problem) return "problem";
    if (!st.installed) return "off";
    return st.current ? "on" : "stale";
  };

  return (
    <Page title={t("claude.title")} subtitle={t("claude.subtitle")}>
      <Group>
        <Row label={t("claude.connection")} description={status()?.settingsPath}>
          <span class="status" data-state={state()}>
            {t(`claude.state.${state()}`)}
          </span>
        </Row>
        <Row label={t("claude.relay")} description={status()?.hookPath}>
          <span class="status" data-state={status()?.hookReady ? "on" : "problem"}>
            {status()?.hookReady ? t("claude.relayReady") : t("claude.relayMissing")}
          </span>
        </Row>
        <Show when={status()?.problem}>
          <div class="row-message" data-kind="error">
            {status()!.problem}
          </div>
        </Show>
        <div class="row row-actions">
          <Show
            when={state() === "on"}
            fallback={
              <Button kind="primary" disabled={!status() || !!status()?.problem || !status()?.hookReady} onClick={() => void plan(true)}>
                {state() === "stale" ? t("claude.update") : t("claude.connect")}
              </Button>
            }
          >
            <Button kind="danger" onClick={() => void plan(false)}>
              {t("claude.disconnect")}
            </Button>
          </Show>
        </div>
      </Group>

      <Show when={preview()}>
        {(p) => (
          <Group title={p().install ? t("claude.previewInstall") : t("claude.previewRemove")} note={t("claude.backupNote", { path: p().backup })}>
            <pre class="diff">
              <For each={p().diff.split("\n").filter((l) => l.length > 0)}>
                {(line) => <span data-kind={line[0] === "+" ? "add" : line[0] === "-" ? "del" : "ctx"}>{line + "\n"}</span>}
              </For>
            </pre>
            <div class="row row-actions">
              <Button onClick={() => setPreview(null)}>{t("claude.cancel")}</Button>
              <Button kind="primary" disabled={busy() || !p().changed} onClick={() => void apply()}>
                {t("claude.apply")}
              </Button>
            </div>
          </Group>
        )}
      </Show>

      <Show when={message()}>
        {(m) => (
          <div class="banner" data-kind={m().kind}>
            {m().text}
          </div>
        )}
      </Show>

      <Group title={t("claude.howTitle")}>
        <div class="howto">
          <p>{t("claude.how1")}</p>
          <p>{t("claude.how2")}</p>
          <p>{t("claude.how3")}</p>
        </div>
      </Group>
    </Page>
  );
}

export function AiPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const [key, setKey] = createSignal("");
  const [message, setMessage] = createSignal<{ kind: "ok" | "error"; text: string } | null>(null);

  const save = async (value: string) => {
    const r = await settingsBridge.aiKeySet(value);
    setKey("");
    if (r.ok) setMessage({ kind: "ok", text: r.value ? t("ai.saved") : t("ai.removed") });
    else setMessage({ kind: "error", text: r.error === "invalid" ? t("ai.invalid") : r.error });
    await props.store.refresh();
  };

  return (
    <Page title={t("ai.title")} subtitle={t("ai.subtitle")}>
      <Group title={t("ai.anthropic")} note={t("ai.keyNote")}>
        <Row label={t("ai.key")} description={s().aiKeyPresent ? t("ai.keyStored") : t("ai.keyMissing")}>
          <span class="status" data-state={s().aiKeyPresent ? "on" : "off"}>
            {s().aiKeyPresent ? t("ai.stored") : t("ai.none")}
          </span>
        </Row>
        <div class="row">
          <input
            class="field"
            type="password"
            autocomplete="off"
            spellcheck={false}
            placeholder={t("ai.keyPlaceholder")}
            value={key()}
            onInput={(e) => setKey(e.currentTarget.value)}
            onKeyDown={(e) => e.key === "Enter" && key().trim() && void save(key())}
          />
          <Button kind="primary" disabled={!key().trim()} onClick={() => void save(key())}>
            {t("ai.save")}
          </Button>
          <Show when={s().aiKeyPresent}>
            <Button kind="danger" onClick={() => void save("")}>
              {t("ai.remove")}
            </Button>
          </Show>
        </div>
      </Group>
      <Show when={message()}>
        {(m) => (
          <div class="banner" data-kind={m().kind}>
            {m().text}
          </div>
        )}
      </Show>
      <Group>
        <Row label={t("ai.model")} description={t("ai.modelHint")}>
          <Select
            label={t("ai.model")}
            value={s().ai.model}
            options={s().models.map((m) => ({ value: m.tag, label: m.name }))}
            onChange={(v) => void props.store.update("ai", { model: v })}
          />
        </Row>
        <Row label={t("ai.webSearch")} description={t("ai.webSearchHint")}>
          <Toggle label={t("ai.webSearch")} checked={s().ai.webSearch} onChange={(v) => void props.store.update("ai", { webSearch: v })} />
        </Row>
      </Group>
    </Page>
  );
}

const PROVIDERS: { id: ProviderId; name: string }[] = [
  { id: "stripe", name: "Stripe" },
  { id: "vercel", name: "Vercel" },
  { id: "github", name: "GitHub" },
  { id: "calcom", name: "Cal.com" },
  { id: "n8n", name: "n8n" },
  { id: "resend", name: "Resend" },
  { id: "notion", name: "Notion" },
];

function SecretField(props: { placeholder: string; present: boolean; onSave: (v: string) => Promise<void>; t: (k: string) => string; plain?: boolean }): JSX.Element {
  const [value, setValue] = createSignal("");
  const save = async (v: string) => {
    await props.onSave(v);
    setValue("");
  };
  return (
    <div class="row">
      <input
        class="field"
        type={props.plain ? "url" : "password"}
        autocomplete="off"
        spellcheck={false}
        placeholder={props.present ? props.t("integrations.replace") : props.placeholder}
        value={value()}
        onInput={(e) => setValue(e.currentTarget.value)}
        onKeyDown={(e) => e.key === "Enter" && value().trim() && void save(value())}
      />
      <Button kind="primary" disabled={!value().trim()} onClick={() => void save(value())}>
        {props.t("ai.save")}
      </Button>
      <Show when={props.present}>
        <Button kind="danger" onClick={() => void save("")}>
          {props.t("ai.remove")}
        </Button>
      </Show>
    </div>
  );
}

export function IntegrationsPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const [error, setError] = createSignal<string | null>(null);
  const enabled = (id: ProviderId) => s().integrations.enabled.includes(id);
  const toggle = (id: ProviderId, on: boolean) => {
    const list = s().integrations.enabled.filter((x) => x !== id);
    void props.store.update("integrations", { enabled: on ? [...list, id] : list });
  };
  const saveKey = async (id: ProviderId | "n8n-url", v: string) => {
    const r = await settingsBridge.integrationKeySet(id, v);
    setError(r.ok ? null : r.error === "bad-url" ? t("integrations.badUrl") : r.error);
    await props.store.refresh();
  };
  return (
    <Page title={t("integrations.title")} subtitle={t("integrations.subtitle")}>
      <Group note={t("integrations.keysNote")}>
        <Row label={t("integrations.announce")} description={t("integrations.announceHint")}>
          <Toggle
            label={t("integrations.announce")}
            checked={s().integrations.announce}
            onChange={(v) => void props.store.update("integrations", { announce: v })}
          />
        </Row>
      </Group>
      <Show when={error()}>
        <div class="banner" data-kind="error">
          {error()}
        </div>
      </Show>
      <For each={PROVIDERS}>
        {(p) => (
          <Group>
            <Row label={p.name} description={t(`integrations.about.${p.id}`)}>
              <span class="status" data-state={s().integrationKeys[p.id] ? "on" : "off"}>
                {s().integrationKeys[p.id] ? t("integrations.keyStored") : t("integrations.noKey")}
              </span>
              <span class="row-gap" />
              <Toggle label={p.name} checked={enabled(p.id)} onChange={(v) => toggle(p.id, v)} />
            </Row>
            <Show when={enabled(p.id)}>
              <Show when={p.id === "n8n"}>
                <SecretField
                  t={t}
                  plain
                  placeholder="https://n8n.example.com"
                  present={s().n8nUrlPresent}
                  onSave={(v) => saveKey("n8n-url", v)}
                />
              </Show>
              <SecretField t={t} placeholder={t(`integrations.keyHint.${p.id}`)} present={s().integrationKeys[p.id]} onSave={(v) => saveKey(p.id, v)} />
            </Show>
          </Group>
        )}
      </For>
    </Page>
  );
}

const PALETTE_KEYS = ["Ctrl+Alt+Space", "Ctrl+Shift+Space", "Alt+Shift+Space", "Ctrl+Alt+K"];
const MEDIA_KEYS = ["Ctrl+Alt+P", "Ctrl+Alt+M", "Ctrl+Shift+F9"];

export function ShortcutsPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const options = (keys: string[]) => [{ value: "off", label: t("shortcuts.off") }, ...keys.map((k) => ({ value: k, label: k }))];
  // Another app may have the shortcut: say so, and which one ASTRA uses instead.
  const hotkeyNote = (which: "palette" | "media") => {
    const st = s().shortcutStatus?.[which];
    if (!st?.requested) return null;
    if (!st.active) return t("shortcuts.taken", { combo: st.requested });
    if (st.active !== st.requested) return t("shortcuts.fallback", { combo: st.requested, active: st.active });
    return null;
  };
  return (
    <Page title={t("shortcuts.title")} subtitle={t("shortcuts.subtitle")}>
      <Group note={t("shortcuts.note")}>
        <Row label={t("shortcuts.palette")} description={hotkeyNote("palette") ?? t("shortcuts.paletteHint")}>
          <Select
            label={t("shortcuts.palette")}
            value={s().shortcuts.palette ?? "off"}
            options={options(PALETTE_KEYS)}
            onChange={(v) => void props.store.update("shortcuts", { palette: v === "off" ? null : v })}
          />
        </Row>
        <Row label={t("shortcuts.media")} description={hotkeyNote("media") ?? t("shortcuts.mediaHint")}>
          <Select
            label={t("shortcuts.media")}
            value={s().shortcuts.media ?? "off"}
            options={options(MEDIA_KEYS)}
            onChange={(v) => void props.store.update("shortcuts", { media: v === "off" ? null : v })}
          />
        </Row>
      </Group>
    </Page>
  );
}

export function ClipboardPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const [cleared, setCleared] = createSignal(false);
  return (
    <Page title={t("clipboard.title")} subtitle={t("clipboard.subtitle")}>
      <Group note={t("clipboard.note")}>
        <Row label={t("clipboard.history")} description={t("clipboard.historyHint")}>
          <Toggle
            label={t("clipboard.history")}
            checked={s().general.clipboardHistory}
            onChange={(v) => void props.store.update("general", { clipboardHistory: v })}
          />
        </Row>
        <div class="row row-actions">
          <Button
            onClick={() => {
              void clipboardBridge.clear();
              setCleared(true);
            }}
          >
            {cleared() ? t("clipboard.cleared") : t("clipboard.clear")}
          </Button>
        </div>
      </Group>
    </Page>
  );
}

export function SystemPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("system.title")} subtitle={t("system.subtitle")}>
      <Group>
        <Row label={t("system.gameMode")} description={t("system.gameModeHint")}>
          <Toggle label={t("system.gameMode")} checked={s().general.gameMode} onChange={(v) => void props.store.update("general", { gameMode: v })} />
        </Row>
      </Group>
      <Group note={t("system.note")}>
        <div class="howto">
          <p>{t("system.view")}</p>
        </div>
      </Group>
    </Page>
  );
}

export function BackupsPage(props: P): JSX.Element {
  const t = tr(props);
  const locale = () => props.store.catalog().tag;
  const [files, setFiles] = createSignal<BackupFile[]>([]);
  const [pending, setPending] = createSignal<BackupSummary | null>(null);
  const [message, setMessage] = createSignal<{ kind: "ok" | "error"; text: string } | null>(null);
  const [busy, setBusy] = createSignal(false);
  onMount(() => void backupBridge.list().then((l) => setFiles(l ?? [])));

  const date = (ms: number) => new Intl.DateTimeFormat(locale(), { dateStyle: "medium", timeStyle: "short" }).format(ms);
  const fail = (error: string) => error !== "not in ASTRA" && setMessage({ kind: "error", text: t("backups.failed", { reason: error }) });
  const create = async () => {
    const r = await backupBridge.create();
    if (r.ok) {
      setFiles(r.value);
      setMessage({ kind: "ok", text: t("backups.made") });
    } else fail(r.error);
  };
  const save = async () => {
    const r = await backupBridge.export();
    if (r.ok && r.value) setMessage({ kind: "ok", text: t("backups.exported", { name: r.value }) });
    else if (!r.ok) fail(r.error);
  };
  const inspect = async (name?: string) => {
    setMessage(null);
    const r = await backupBridge.inspect(name);
    if (r.ok && r.value) setPending(r.value);
    else if (!r.ok && r.error !== "not in ASTRA") setMessage({ kind: "error", text: t("backups.invalid", { reason: r.error }) });
  };
  const restore = async () => {
    setBusy(true);
    const r = await backupBridge.restore();
    // On success ASTRA restarts and this window goes with it.
    if (!r.ok) {
      setBusy(false);
      fail(r.error);
    }
  };

  return (
    <Page title={t("backups.title")} subtitle={t("backups.subtitle")}>
      <Show when={message()}>
        {(m) => (
          <div class="banner" data-kind={m().kind}>
            {m().text}
          </div>
        )}
      </Show>
      <Show
        when={pending()}
        fallback={
          <>
            <Group note={t("backups.secretsNote")}>
              <Row label={t("backups.create")} description={t("backups.createHint")}>
                <Button kind="primary" onClick={() => void create()}>
                  {t("backups.createButton")}
                </Button>
              </Row>
              <Row label={t("backups.export")} description={t("backups.exportHint")}>
                <Button onClick={() => void save()}>{t("backups.exportButton")}</Button>
              </Row>
              <Row label={t("backups.import")} description={t("backups.importHint")}>
                <Button onClick={() => void inspect()}>{t("backups.importButton")}</Button>
              </Row>
            </Group>
            <Group title={t("backups.local")} note={files().length === 0 ? t("backups.none") : t("backups.keep")}>
              <For each={files()}>
                {(f) => (
                  <Row label={date(f.modifiedMs)} description={f.name}>
                    <Button onClick={() => void inspect(f.name)}>{t("backups.restore")}</Button>
                  </Row>
                )}
              </For>
              <div class="row row-actions">
                <Button onClick={() => void settingsBridge.openFolder("backups")}>{t("backups.openFolder")}</Button>
              </div>
            </Group>
          </>
        }
      >
        {(s) => (
          <Group title={t("backups.confirmTitle")} note={t("backups.confirmNote")}>
            <div class="backup-summary">
              <p>{t("backups.from", { date: date(s().createdAtMs), version: s().appVersion })}</p>
              <p>
                <strong>{t("backups.holds")}</strong> {s().parts.map((p) => t(`${p}.title`)).join(", ") || t("backups.empty")}
              </p>
            </div>
            <div class="row row-actions">
              <Button
                onClick={() => {
                  setPending(null);
                  void backupBridge.discard();
                }}
              >
                {t("backups.cancel")}
              </Button>
              <Button kind="primary" disabled={busy()} onClick={() => void restore()}>
                {t("backups.restoreNow")}
              </Button>
            </div>
          </Group>
        )}
      </Show>
    </Page>
  );
}

export function PrivacyPage(props: P): JSX.Element {
  const t = tr(props);
  return (
    <Page title={t("privacy.title")}>
      <Group>
        <div class="howto">
          <p>{t("privacy.local")}</p>
          <p>{t("privacy.telemetry")}</p>
          <p>{t("privacy.agents")}</p>
        </div>
        <div class="row row-actions">
          <Button onClick={() => void settingsBridge.openFolder("data")}>{t("privacy.openData")}</Button>
        </div>
      </Group>
    </Page>
  );
}

export function DeveloperPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("developer.title")}>
      <Group>
        <Row label={t("developer.outline")} description={t("developer.outlineHint")}>
          <Toggle label={t("developer.outline")} checked={s().developer.outline} onChange={(v) => void props.store.update("developer", { outline: v })} />
        </Row>
        <Row label={t("developer.verbose")} description={t("developer.verboseHint")}>
          <Toggle label={t("developer.verbose")} checked={s().developer.verbose} onChange={(v) => void props.store.update("developer", { verbose: v })} />
        </Row>
        <div class="row row-actions">
          <Button onClick={() => void settingsBridge.openFolder("logs")}>{t("developer.openLogs")}</Button>
        </div>
      </Group>
    </Page>
  );
}

export function AboutPage(props: P): JSX.Element {
  const t = tr(props);
  const [notices] = createResource(async () => (IS_TAURI ? await settingsBridge.notices() : "THIRD_PARTY_NOTICES.md"));
  return (
    <Page title={t("about.title")}>
      <div class="about">
        <div class="about-mark" aria-hidden="true" />
        <div>
          <div class="about-name">ASTRA</div>
          <div class="about-version">{t("about.version", { version: props.store.snap()?.version ?? "" })}</div>
        </div>
      </div>
      <Group title={t("about.licenses")}>
        <pre class="notices">{notices() ?? ""}</pre>
      </Group>
    </Page>
  );
}

export function soonPage(props: P, id: string): JSX.Element {
  const t = tr(props);
  return <ComingSoon title={t(`${id}.title`)} text={t(`${id}.soon`)} soon={t("soon")} />;
}
