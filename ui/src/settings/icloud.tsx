// iCloud in Settings › iPhone (and a row on Today): the iCloud calendar and
// the iPhone's photos in Files.
//
// «Conectar» works as the integrations' does (settings/live.tsx): it opens
// account.apple.com, shows the short steps to make an app-specific password
// and asks for the Apple ID and that password. Rust checks them with iCloud
// (CalDAV, crates/astra-core/src/icloud.rs), keeps the password in the
// system's credential store and answers with the calendars found: the
// password never comes back to this page. Both are off by default.
// With iCloud connected, «Fotos de los contactos» reads the iCloud contacts
// too (CardDAV, crates/astra-app/src/contacts.rs) for the calls' and the
// iPhone messages' photos; «Favorito en Apple Music» puts a ♥ in Music.
// Both off by default. Preview: `?icloud&contacts`, `&applemusic`.

import { createResource, createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import { contactsBridge, DEFAULT_ICLOUD, IS_TAURI, NOT_IN_ASTRA, icloudBridge, type ContactsStatus, type IcloudCalendar, type IcloudCalendars, type IcloudStatus } from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { leave } from "../shared/leave";
import { Button, Group, Row, Toggle } from "./controls";
import { ICLOUD_STEPS, TODAY_ERRORS } from "./meta";
import { goToPage } from "./nav";
import type { SettingsStore } from "./store";

type P = { store: SettingsStore };

const query = () => new URLSearchParams(location.search);

/** The browser preview: `?icloud` connected (store.ts), `?icloudConnect`
 *  the steps open, `?icloudError=<code>` that error shown. */
function demoStatus(): IcloudStatus {
  const connected = query().has("icloud");
  return {
    password: connected,
    readAt: connected ? Date.now() - 4 * 60_000 : null,
    events: connected ? 7 : 0,
    error: query().get("icloudError"),
    photosWatching: connected ? "C:\\Users\\Jose\\Pictures\\iCloud Photos\\Photos" : null,
    photosFolder: "C:\\Users\\Jose\\Pictures\\iCloud Photos\\Photos",
    photosFound: connected,
  };
}

function useIcloud(props: P) {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.apple.${k}`, a);
  const s = () => props.store.snap()!;
  const cloud = (): IcloudCalendars => ({ ...DEFAULT_ICLOUD, ...(s().general.today.icloud ?? {}) });
  const save = (patch: Partial<IcloudCalendars>) => void props.store.update("general", { today: { ...s().general.today, icloud: { ...cloud(), ...patch } } });
  const [status, { refetch }] = createResource(async () => (IS_TAURI ? await icloudBridge.status() : demoStatus()));
  const why = (code: string) =>
    (TODAY_ERRORS as readonly string[]).includes(code) ? props.store.catalog().t(`settings.today.error.${code}`) : props.store.describe(code);
  return { t, s, cloud, save, status, refetch, why };
}

/** The two groups of Settings › iPhone: the iCloud calendar and the photos. */
export function IcloudGroups(props: P): JSX.Element {
  const { t, s, cloud, save, status, refetch, why } = useIcloud(props);
  const connected = () => cloud().account !== "";
  const [connecting, setConnecting] = createSignal(!IS_TAURI && query().has("icloudConnect"));
  const [problem, setProblem] = createSignal<string | null>(null);
  const [reloading, setReloading] = createSignal(false);
  let steps: HTMLDivElement | undefined;

  const open = async () => {
    setProblem(null);
    setConnecting(true);
    const r = await icloudBridge.openPage();
    if (!r.ok && r.error !== NOT_IN_ASTRA) setProblem(why(r.error));
  };
  const close = () => leave([steps], () => setConnecting(false));
  const connectedNow = async () => {
    setConnecting(false);
    setProblem(null);
    await props.store.refresh();
    await refetch();
  };
  const reload = async () => {
    setReloading(true);
    setProblem(null);
    const r = await icloudBridge.reload();
    setReloading(false);
    if (!r.ok && r.error !== NOT_IN_ASTRA) setProblem(why(r.error));
    await props.store.refresh();
    await refetch();
  };
  const disconnect = async () => {
    const r = await icloudBridge.disconnect();
    if (!r.ok && r.error !== NOT_IN_ASTRA) setProblem(why(r.error));
    if (!IS_TAURI) save({ ...DEFAULT_ICLOUD });
    await props.store.refresh();
    await refetch();
  };
  const choose = (url: string, on: boolean) => save({ calendars: cloud().calendars.map((c) => (c.url === url ? { ...c, on } : c)) });
  /** The last reading's error, while connected (a wrong password, no network). */
  const lastError = () => {
    const e = status()?.error;
    return connected() && e && !problem() ? why(e) : null;
  };
  const stateText = () => {
    if (!connected()) return t("icloudNotConnected");
    const st = status();
    if (st?.readAt && cloud().on) return `${t("icloudConnected", { who: cloud().account })} · ${t("icloudRead", { ago: props.store.catalog().ago(st.readAt), count: st.events })}`;
    return t("icloudConnected", { who: cloud().account });
  };

  // The photos.
  const photosOn = () => s().general.iphonePhotos ?? false;
  const chosenFolder = () => s().general.iphonePhotosFolder ?? "";
  const folderText = () => {
    const st = status();
    if (chosenFolder()) return t("photosFolderChosen", { path: chosenFolder() });
    if (st?.photosFound && st.photosFolder) return t("photosFolderAuto", { path: st.photosFolder });
    return t("photosFolderMissing");
  };
  const pick = async () => {
    const r = await icloudBridge.pickPhotos();
    if (!r.ok && r.error !== NOT_IN_ASTRA) setProblem(why(r.error));
    await props.store.refresh();
    await refetch();
  };
  const setPhotos = (patch: { iphonePhotos?: boolean; iphonePhotosFolder?: string; iphonePhotosAlert?: boolean }) => {
    void props.store.update("general", patch).then(() => window.setTimeout(() => void refetch(), 600));
  };
  const photosState = () => {
    const st = status();
    if (!photosOn()) return { state: "off", label: t("photosOff") };
    if (st?.photosWatching) return { state: "on", label: t("photosWatching") };
    return { state: "problem", label: t("photosWaiting") };
  };

  return (
    <>
      <Group title={t("icloudTitle")} note={t("icloudNote")}>
        <Row label={t("icloudCalendar")} description={t("icloudCalendarHint")} info={t("icloudCalendarInfo")}>
          <span class="status" data-state={connected() ? (lastError() ? "problem" : "on") : "off"}>
            {connected() ? t("icloudConnectedShort") : t("icloudNotConnected")}
          </span>
          <span class="row-gap" />
          <Toggle label={t("icloudCalendar")} checked={connected() && cloud().on} disabled={!connected()} onChange={(v) => save({ on: v })} />
        </Row>
        <Show when={problem() ?? lastError()}>
          {(e) => (
            <div class="banner" data-kind="error" role="alert">
              {e()}
            </div>
          )}
        </Show>
        <Show
          when={connected()}
          fallback={
            <Show
              when={connecting()}
              fallback={
                <div class="row live-actions ic-in">
                  <Button kind="primary" onClick={() => void open()}>
                    {t("icloudConnect")}
                  </Button>
                </div>
              }
            >
              <div ref={steps}>
                <IcloudSteps store={props.store} t={t} why={why} onReopen={() => void icloudBridge.openPage()} onCancel={close} onConnected={connectedNow} />
              </div>
            </Show>
          }
        >
          <Row label={stateText()} description={t("icloudStored")}>
            <Button onClick={() => void disconnect()}>{t("icloudDisconnect")}</Button>
          </Row>
          <div class="live-repos ic-in">
            <div class="live-repos-head">
              <span>{t("icloudCalendars")}</span>
              <Button kind="plain" disabled={reloading()} onClick={() => void reload()}>
                {reloading() ? t("icloudSearching") : t("icloudReload")}
              </Button>
            </div>
            <Show when={cloud().calendars.length > 0} fallback={<p class="live-hint">{t("icloudNone")}</p>}>
              <ul class="live-repo-list" role="list" aria-label={t("icloudCalendars")}>
                <For each={cloud().calendars}>{(c) => <CalendarChoice c={c} disabled={!cloud().on} onChange={(v) => choose(c.url, v)} />}</For>
              </ul>
            </Show>
          </div>
        </Show>
      </Group>

      <ContactsGroup store={props.store} connected={connected()} />

      <Group title={t("musicTitle")} note={t("musicNote")}>
        <Row label={t("musicFavorite")} description={t("musicFavoriteHint")} info={t("musicFavoriteInfo")}>
          <Toggle label={t("musicFavorite")} checked={s().general.appleMusicFavorite ?? false} onChange={(v) => void props.store.update("general", { appleMusicFavorite: v })} />
        </Row>
      </Group>

      <Group title={t("photosTitle")} note={t("photosNote")}>
        <Row label={t("photos")} description={t("photosHint")} info={t("photosInfo")}>
          <Show when={photosOn()}>
            <span class="status ic-in" data-state={photosState().state}>
              {photosState().label}
            </span>
            <span class="row-gap" />
          </Show>
          <Toggle label={t("photos")} checked={photosOn()} onChange={(v) => setPhotos({ iphonePhotos: v })} />
        </Row>
        <Row label={t("photosFolder")} description={folderText()} disabled={!photosOn()}>
          <Show when={chosenFolder()}>
            <Button kind="plain" disabled={!photosOn()} onClick={() => setPhotos({ iphonePhotosFolder: "" })}>
              {t("photosAuto")}
            </Button>
          </Show>
          <Button disabled={!photosOn()} onClick={() => void pick()}>
            {t("photosPick")}
          </Button>
        </Row>
        <Row label={t("photosAlert")} description={t("photosAlertHint")} disabled={!photosOn()}>
          <Toggle label={t("photosAlert")} checked={photosOn() && (s().general.iphonePhotosAlert ?? false)} disabled={!photosOn()} onChange={(v) => setPhotos({ iphonePhotosAlert: v })} />
        </Row>
      </Group>
    </>
  );
}

/** The browser preview's contacts (`?icloud&contacts`). */
function demoContacts(): ContactsStatus {
  return { count: 214, photos: 87, readAt: Date.now() - 3 * 3_600_000, busy: false, error: null };
}

/** «Fotos de los contactos»: its switch (iCloud connected first), how many
 *  are kept and «Actualizar ahora». */
function ContactsGroup(props: P & { connected: boolean }): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.apple.${k}`, a);
  const s = () => props.store.snap()!;
  const on = () => props.connected && (s().general.contactPhotos ?? false);
  const [status, { refetch, mutate }] = createResource(async () => (IS_TAURI ? await contactsBridge.status() : demoContacts()));
  const [busy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string | null>(null);
  const why = (code: string) =>
    (TODAY_ERRORS as readonly string[]).includes(code) ? props.store.catalog().t(`settings.today.error.${code}`) : props.store.describe(code);
  // Turned on: the first reading takes a moment; ask how it went meanwhile.
  let poll: number | undefined;
  const watch = () => {
    window.clearInterval(poll);
    let n = 0;
    poll = window.setInterval(() => {
      void refetch();
      if (++n >= 20 || (status()?.readAt && !status()?.busy)) window.clearInterval(poll);
    }, 1500);
  };
  onCleanup(() => window.clearInterval(poll));
  const set = (v: boolean) => {
    setProblem(null);
    void props.store.update("general", { contactPhotos: v }).then(() => {
      if (v) watch();
      else void refetch();
    });
  };
  const refresh = async () => {
    setBusy(true);
    setProblem(null);
    const r = await contactsBridge.refresh();
    setBusy(false);
    if (r.ok) mutate(r.value);
    else if (r.error !== NOT_IN_ASTRA) setProblem(why(r.error));
  };
  const reading = () => busy() || (status()?.busy ?? false);
  const stateText = () => {
    const st = status();
    if (reading()) return t("contactsReading");
    if (!st?.readAt) return t("contactsNever");
    return t("contactsRead", { count: st.count, photos: st.photos, ago: props.store.catalog().ago(st.readAt) });
  };
  const error = () => problem() ?? (on() && status()?.error ? why(status()!.error!) : null);
  return (
    <Group title={t("contactsTitle")} note={t("contactsNote")}>
      <Row label={t("contacts")} description={props.connected ? t("contactsHint") : t("contactsNeedsIcloud")} info={t("contactsInfo")} disabled={!props.connected}>
        <Toggle label={t("contacts")} checked={on()} disabled={!props.connected} onChange={set} />
      </Row>
      <Show when={on()}>
        <Row label={stateText()}>
          <span class="ic-row" aria-hidden="true" />
          <Button disabled={reading()} onClick={() => void refresh()}>
            {reading() ? t("contactsReading") : t("contactsRefresh")}
          </Button>
        </Row>
      </Show>
      <Show when={on() && error()}>
        {(e) => (
          <div class="banner ic-in" data-kind="error" role="alert">
            {e()}
          </div>
        )}
      </Show>
    </Group>
  );
}

function CalendarChoice(props: { c: IcloudCalendar; disabled: boolean; onChange: (on: boolean) => void }): JSX.Element {
  return (
    <li class="live-repo">
      <label class="live-check" data-disabled={props.disabled ? "" : undefined}>
        <input type="checkbox" checked={props.c.on} disabled={props.disabled} onChange={(e) => props.onChange(e.currentTarget.checked)} />
        <i class="ic-dot" style={{ "--dot": props.c.color || "var(--accent)" }} aria-hidden="true" />
        <span>{props.c.name}</span>
      </label>
    </li>
  );
}

/**
 * «Conectar»: account.apple.com is open in the browser; four short steps,
 * the Apple ID and the app-specific password. Checked with iCloud before
 * anything is kept.
 */
function IcloudSteps(props: {
  store: SettingsStore;
  t: (k: string, a?: Args) => string;
  why: (code: string) => string;
  onReopen: () => void;
  onCancel: () => void;
  onConnected: () => Promise<void>;
}): JSX.Element {
  const t = props.t;
  const [account, setAccount] = createSignal(IS_TAURI ? "" : "jose@icloud.com");
  const [password, setPassword] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string | null>(!IS_TAURI && query().get("icloudError") ? props.why(query().get("icloudError")!) : null);
  let field: HTMLInputElement | undefined;
  onMount(() => field?.focus({ preventScroll: true }));

  const ready = () => account().includes("@") && password().trim() !== "";
  const save = async () => {
    if (busy() || !ready()) return;
    setBusy(true);
    setProblem(null);
    const r = await icloudBridge.connect(account().trim(), password());
    setBusy(false);
    if (r.ok) {
      setPassword("");
      await props.onConnected();
    } else if (r.error !== NOT_IN_ASTRA) {
      setProblem(props.why(r.error));
    }
  };

  return (
    <div class="live-steps" aria-busy={busy()}>
      <ol class="live-step-list">
        <For each={Array.from({ length: ICLOUD_STEPS }, (_, i) => i + 1)}>{(n) => <li>{t(`icloudSteps.${n}`)}</li>}</For>
      </ol>
      <p class="live-more-text live-steps-note">{t("icloudTwoFactor")}</p>
      <div class="ic-fields">
        <input
          ref={field}
          class="field"
          type="email"
          autocomplete="username"
          spellcheck={false}
          aria-label={t("icloudAppleId")}
          placeholder={t("icloudAppleId")}
          value={account()}
          onInput={(e) => {
            setAccount(e.currentTarget.value);
            setProblem(null);
          }}
        />
        <div class="live-key-row">
          <input
            class="field"
            type="password"
            autocomplete="off"
            spellcheck={false}
            aria-label={t("icloudPassword")}
            placeholder={t("icloudPassword")}
            value={password()}
            onInput={(e) => {
              setPassword(e.currentTarget.value);
              setProblem(null);
            }}
            onKeyDown={(e) => e.key === "Enter" && void save()}
          />
          <Button kind="primary" disabled={busy() || !ready()} onClick={() => void save()}>
            {busy() ? t("icloudChecking") : t("icloudSave")}
          </Button>
        </div>
      </div>
      <Show when={busy()}>
        <span class="live-wait ic-in" aria-live="polite">
          <i class="live-spinner" aria-hidden="true" />
          {t("icloudCheckingWith")}
        </span>
      </Show>
      <Show when={problem()}>
        <p class="live-problem ic-in" role="alert">
          {problem()}
        </p>
      </Show>
      <div class="live-actions live-steps-foot">
        <Button kind="plain" onClick={props.onReopen}>
          {t("icloudReopen")} ↗
        </Button>
        <span class="live-spacer" />
        <Button kind="plain" onClick={props.onCancel}>
          {t("icloudCancel")}
        </Button>
      </div>
    </div>
  );
}

/** Settings › Today: the iCloud calendar, switched here and set up in Settings › iPhone. */
export function IcloudTodayRow(props: P): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.today.${k}`, a);
  const s = () => props.store.snap()!;
  const cloud = (): IcloudCalendars => ({ ...DEFAULT_ICLOUD, ...(s().general.today.icloud ?? {}) });
  const connected = () => cloud().account !== "";
  const shown = () => cloud().calendars.filter((c) => c.on).length;
  return (
    <Row label={t("icloud")} description={connected() ? t("icloudOn", { who: cloud().account, count: shown() }) : t("icloudHint")}>
      <Show when={connected()}>
        <Toggle
          label={t("icloud")}
          checked={cloud().on}
          onChange={(v) => void props.store.update("general", { today: { ...s().general.today, icloud: { ...cloud(), on: v } } })}
        />
        <span class="row-gap" />
      </Show>
      <Button onClick={() => goToPage("apple")}>{connected() ? t("icloudSettings") : t("icloudConnect")}</Button>
    </Row>
  );
}
