// Settings › iPhone and AirPods: the AirPods card, «AirPods conectados»,
// ear detection and noise control (experimental: Linux only, Windows would
// need a driver; crates/astra-app/src/airpods.rs), the iPhone's notifications
// and files (what already works through Phone Link and LocalSend; «Avisos del
// iPhone con su app» shows each Phone Link notification as its iPhone app's:
// crates/astra-core/src/phone_link.rs, off by default), iPhone
// Shortcuts → the island (off until asked for: a listener on the home
// network, with a token), «Del iPhone al PC» on the same listener and token
// (its Focus, «Abrir en el PC», its battery, «Mandar al PC»: iphone.tsx; «Oye
// Siri», the clipboard, Reminders and notes: siri.tsx), and «Bloquear al alejarte»: ASTRA locks the PC
// itself when the paired iPhone goes out of range (crates/astra-app/src/
// proximity.rs), with a live status while the page is open; Windows' own
// Dynamic Lock is only linked; and iCloud (settings/icloud.tsx): the iCloud
// calendar on Today and the iPhone's photos in Files, both off until asked
// for. Each says plainly what it can and cannot do.

import { createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import {
  airpodsBridge,
  appleBridge,
  IS_TAURI,
  NOT_IN_ASTRA,
  on,
  DEFAULT_PHONE_PUSH,
  FIND_MY_URL,
  integrationsBridge,
  pushBridge,
  remoteBridge,
  shortcutsBridge,
  type AppleStatus,
  type FeaturesConfig,
  type HearingStatus,
  type LockState,
  type NoiseStatus,
  type PhonePush,
  type PushStatus,
  type RemoteSetup,
  type ShortcutsSetup,
  type ShortcutsStatus,
} from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { Button, Group, HowTo, Page, Row, Segmented, Select, Toggle } from "./controls";
import { IcloudGroups } from "./icloud";
import { goToPage } from "./nav";
import { IphoneSection } from "./iphone";
import { SiriSection } from "./siri";
import { maskToken } from "../state/shortcut";
import { linger } from "../shared/linger";
import { welcomeMinutes } from "./meta";
import type { SettingsStore } from "./store";

type P = { store: SettingsStore };

/** Rows that come and go with a switch: they unfold in and fold away
 *  (a short fade with reduced motion). */
export function Reveal(props: { when: boolean; children: JSX.Element }): JSX.Element {
  const reduced = () => document.documentElement.hasAttribute("data-reduced") || matchMedia("(prefers-reduced-motion: reduce)").matches;
  const l = linger(() => (props.when ? true : null), () => (reduced() ? 120 : 260));
  return (
    <Show when={l.shown()}>
      <div class="apple-reveal" data-leaving={l.leaving() ? "" : undefined}>
        <div class="apple-reveal-inner">{props.children}</div>
      </div>
    </Show>
  );
}

/** The browser preview: a PC with an iPhone and AirPods paired. */
const PREVIEW_STATUS: AppleStatus = {
  dynamicLock: { supported: true, enabled: false, managed: false },
  phones: [{ id: "D0D2B0123456", name: "iPhone de Jose" }],
  audio: ["AirPods Pro de Jose"],
};
const PREVIEW_QR = { size: 29, path: "M0 0h7v1h-7zM8 0h1v1h-1zM10 0h6v1h-6zM19 0h1v1h-1zM22 0h7v1h-7zM0 1h1v1h-1zM6 1h1v1h-1zM8 1h2v1h-2zM11 1h1v1h-1zM13 1h1v1h-1zM16 1h2v1h-2zM20 1h1v1h-1zM22 1h1v1h-1zM28 1h1v1h-1zM0 2h1v1h-1zM2 2h3v1h-3zM6 2h1v1h-1zM9 2h4v1h-4zM16 2h1v1h-1zM18 2h2v1h-2zM22 2h1v1h-1zM24 2h3v1h-3zM28 2h1v1h-1zM0 3h1v1h-1zM2 3h3v1h-3zM6 3h1v1h-1zM8 3h2v1h-2zM12 3h1v1h-1zM14 3h2v1h-2zM17 3h2v1h-2zM20 3h1v1h-1zM22 3h1v1h-1zM24 3h3v1h-3zM28 3h1v1h-1zM0 4h1v1h-1zM2 4h3v1h-3zM6 4h1v1h-1zM10 4h1v1h-1zM14 4h1v1h-1zM16 4h5v1h-5zM22 4h1v1h-1zM24 4h3v1h-3zM28 4h1v1h-1zM0 5h1v1h-1zM6 5h1v1h-1zM11 5h1v1h-1zM13 5h1v1h-1zM15 5h3v1h-3zM19 5h2v1h-2zM22 5h1v1h-1zM28 5h1v1h-1zM0 6h7v1h-7zM8 6h1v1h-1zM10 6h1v1h-1zM12 6h1v1h-1zM14 6h1v1h-1zM16 6h1v1h-1zM18 6h1v1h-1zM20 6h1v1h-1zM22 6h7v1h-7zM8 7h2v1h-2zM15 7h3v1h-3zM0 8h1v1h-1zM2 8h2v1h-2zM5 8h3v1h-3zM12 8h2v1h-2zM15 8h1v1h-1zM17 8h1v1h-1zM19 8h2v1h-2zM22 8h1v1h-1zM25 8h1v1h-1zM27 8h2v1h-2zM0 9h1v1h-1zM2 9h1v1h-1zM4 9h1v1h-1zM7 9h2v1h-2zM11 9h1v1h-1zM13 9h3v1h-3zM19 9h1v1h-1zM22 9h1v1h-1zM24 9h1v1h-1zM28 9h1v1h-1zM0 10h1v1h-1zM5 10h4v1h-4zM10 10h1v1h-1zM12 10h2v1h-2zM16 10h1v1h-1zM20 10h2v1h-2zM26 10h2v1h-2zM0 11h1v1h-1zM7 11h1v1h-1zM11 11h1v1h-1zM16 11h1v1h-1zM18 11h1v1h-1zM25 11h1v1h-1zM28 11h1v1h-1zM0 12h7v1h-7zM10 12h1v1h-1zM12 12h1v1h-1zM14 12h2v1h-2zM17 12h5v1h-5zM23 12h1v1h-1zM25 12h2v1h-2zM2 13h2v1h-2zM8 13h2v1h-2zM11 13h2v1h-2zM14 13h1v1h-1zM16 13h1v1h-1zM19 13h5v1h-5zM27 13h2v1h-2zM0 14h8v1h-8zM9 14h2v1h-2zM13 14h1v1h-1zM15 14h5v1h-5zM24 14h5v1h-5zM0 15h1v1h-1zM2 15h1v1h-1zM10 15h3v1h-3zM14 15h1v1h-1zM16 15h1v1h-1zM21 15h1v1h-1zM23 15h1v1h-1zM27 15h1v1h-1zM1 16h2v1h-2zM4 16h6v1h-6zM14 16h3v1h-3zM18 16h1v1h-1zM23 16h2v1h-2zM27 16h1v1h-1zM1 17h2v1h-2zM7 17h1v1h-1zM9 17h1v1h-1zM12 17h1v1h-1zM14 17h1v1h-1zM16 17h1v1h-1zM18 17h1v1h-1zM26 17h2v1h-2zM0 18h1v1h-1zM4 18h4v1h-4zM9 18h1v1h-1zM11 18h1v1h-1zM13 18h4v1h-4zM18 18h1v1h-1zM22 18h1v1h-1zM25 18h2v1h-2zM3 19h1v1h-1zM5 19h1v1h-1zM11 19h4v1h-4zM17 19h1v1h-1zM19 19h2v1h-2zM22 19h2v1h-2zM26 19h1v1h-1zM1 20h3v1h-3zM5 20h2v1h-2zM8 20h3v1h-3zM13 20h2v1h-2zM16 20h11v1h-11zM8 21h1v1h-1zM10 21h2v1h-2zM15 21h2v1h-2zM19 21h2v1h-2zM24 21h5v1h-5zM0 22h7v1h-7zM8 22h1v1h-1zM14 22h2v1h-2zM17 22h4v1h-4zM22 22h1v1h-1zM24 22h2v1h-2zM27 22h1v1h-1zM0 23h1v1h-1zM6 23h1v1h-1zM8 23h1v1h-1zM11 23h5v1h-5zM18 23h3v1h-3zM24 23h2v1h-2zM0 24h1v1h-1zM2 24h3v1h-3zM6 24h1v1h-1zM9 24h2v1h-2zM12 24h1v1h-1zM17 24h1v1h-1zM20 24h7v1h-7zM28 24h1v1h-1zM0 25h1v1h-1zM2 25h3v1h-3zM6 25h1v1h-1zM8 25h1v1h-1zM11 25h2v1h-2zM17 25h2v1h-2zM24 25h1v1h-1zM26 25h2v1h-2zM0 26h1v1h-1zM2 26h3v1h-3zM6 26h1v1h-1zM8 26h2v1h-2zM13 26h2v1h-2zM16 26h2v1h-2zM20 26h2v1h-2zM28 26h1v1h-1zM0 27h1v1h-1zM6 27h1v1h-1zM10 27h1v1h-1zM14 27h2v1h-2zM20 27h2v1h-2zM23 27h2v1h-2zM27 27h1v1h-1zM0 28h7v1h-7zM8 28h1v1h-1zM10 28h1v1h-1zM12 28h4v1h-4zM18 28h1v1h-1zM20 28h2v1h-2zM23 28h3v1h-3zM27 28h1v1h-1z" };
const PREVIEW_SETUP: ShortcutsSetup = {
  url: "http://192.168.1.20:50123/push",
  base: "http://192.168.1.20:50123",
  token: "q8V3nZ0rT1xYk6Pw2Lm9AsD4fG7hJ5cB0eR3uI8oW1y",
  urlQr: PREVIEW_QR,
  tokenQr: PREVIEW_QR,
};
const PREVIEW_REMOTE: RemoteSetup = {
  link: "https://192.168.1.20:50123/r#k=•••",
  qr: PREVIEW_QR,
  authorityLink: "http://192.168.1.20:50123/r/ca.cer",
  authorityQr: PREVIEW_QR,
  secure: true,
};
const PREVIEW_SHORTCUTS: ShortcutsStatus = { on: true, port: 50123, urls: ["http://192.168.1.20:50123/push"], error: null };

type Tab = "airpods" | "iphone" | "icloud" | "shortcuts";
/** The tab left open: coming back to the page finds it so. */
let lastTab: Tab | null = null;

export function ApplePage(props: P): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.apple.${k}`, a);
  const s = () => props.store.snap()!;
  const windows = () => s().platform?.os !== "linux";
  const setFeature = (id: "airpods" | "shortcuts" | "remote", v: boolean) => void props.store.update("features", { [id]: v } as Partial<FeaturesConfig>);
  const linux = () => s().platform?.os === "linux";
  const pillOn = () => s().general.airpodsPill ?? false;
  const earOn = () => s().general.airpodsEar ?? false;
  const noiseOn = () => s().general.airpodsNoise ?? false;
  const [noise, setNoise] = createSignal<NoiseStatus | null>(null);
  // The smarter three (crates/astra-app airpods_smart.rs).
  const switchOn = () => s().general.airpodsSwitch ?? false;
  const backOn = () => s().general.airpodsSwitchBack ?? false;
  const loudOn = () => (s().general.airpodsLoud ?? false) && windows();
  const leftOn = () => (s().general.airpodsLeft ?? false) && windows();
  const [hearing, setHearing] = createSignal<HearingStatus | null>(IS_TAURI ? null : { supported: true, on: true, percent: 64, nowDb: 78 });
  onMount(() => {
    if (!IS_TAURI) return;
    // How the week stands, while the page is open and the warning on.
    const look = () => loudOn() && void airpodsBridge.hearing().then((v) => v && setHearing(v));
    look();
    const every = setInterval(look, 5000);
    onCleanup(() => clearInterval(every));
  });
  const hearingText = () => {
    const h = hearing();
    const percent = props.store.catalog().number(Math.round(h?.percent ?? 0));
    return h?.nowDb != null ? t("loudWeekNow", { percent, db: Math.round(h.nowDb) }) : t("loudWeekText", { percent });
  };

  const [apple, setApple] = createSignal<AppleStatus | null>(IS_TAURI ? null : PREVIEW_STATUS);
  const [lockState, setLockState] = createSignal<LockState | null>(IS_TAURI ? null : "near");
  const [sc, setSc] = createSignal<ShortcutsStatus | null>(IS_TAURI ? null : PREVIEW_SHORTCUTS);
  const [setup, setSetup] = createSignal<ShortcutsSetup | null>(IS_TAURI ? null : PREVIEW_SETUP);
  const [qrOf, setQrOf] = createSignal<"url" | "token">("url");
  const [scNote, setScNote] = createSignal<string | null>(null);
  const [remote, setRemote] = createSignal<RemoteSetup | null>(IS_TAURI ? null : PREVIEW_REMOTE);
  const [rmNote, setRmNote] = createSignal<string | null>(null);
  const refreshSetup = () => {
    void shortcutsBridge.setup().then((v) => v && setSetup(v));
    void remoteBridge.setup().then((v) => v && setRemote(v));
  };
  onMount(() => {
    void appleBridge.status().then((v) => v && setApple(v));
    void shortcutsBridge.status().then((v) => v && setSc(v));
    refreshSetup();
    // «Bloquear al alejarte»: how it stands, while the page is open.
    const lookLock = () => void appleBridge.lockState().then((v) => v && setLockState(v.state));
    lookLock();
    const every = setInterval(lookLock, 3000);
    onCleanup(() => clearInterval(every));
    if (IS_TAURI) void airpodsBridge.noise().then((v) => v && setNoise(v));
    const offNoise = on<NoiseStatus>("astra://airpods-noise", (v) => setNoise(v));
    onCleanup(() => void offNoise.then((f) => f()));
    const off = on<ShortcutsStatus>("astra://shortcuts", (v) => {
      setSc(v);
      refreshSetup();
    });
    onCleanup(() => void off.then((f) => f()));
  });

  const lockOn = () => s().general.lockAway ?? false;
  const welcomeOn = () => s().general.welcomeBack ?? false;
  const onlyAway = () => s().general.welcomeOnlyAway ?? true;
  const phones = () => apple()?.phones ?? [];
  /** The chosen iPhone, if it is still paired. */
  const lockPhone = () => phones().find((p) => p.id === s().general.lockPhone) ?? null;
  /** Switched on with none chosen: the only paired iPhone, if there is one. */
  const setLock = (v: boolean) => {
    const only = phones().length === 1 ? phones()[0].id : null;
    void props.store.update("general", v && !lockPhone() && only ? { lockAway: true, lockPhone: only } : { lockAway: v });
  };
  const lockStatus = () => {
    const st = lockState();
    if (!lockPhone() || st === "noPhone") return { state: "off", label: t("lockNoPhone"), text: phones().length > 0 ? t("lockChoose") : t("pairedPhoneNone") };
    switch (st) {
      case "near":
        return { state: "on", label: t("lockNear"), text: t("lockNearHint") };
      case "away":
        return { state: "stale", label: t("lockAway"), text: t("lockAwayHint") };
      case "notSeen":
        return { state: "problem", label: t("lockNotSeen"), text: t("lockNotSeenHint") };
      case "unavailable":
        return { state: "problem", label: t("lockNoBluetooth"), text: t("lockNoBluetoothHint") };
      default:
        return { state: "off", label: t("lockChecking"), text: t("lockCheckingHint") };
    }
  };
  const copy = async (what: "url" | "token") => {
    const r = await shortcutsBridge.copySetup(what);
    setScNote(r.ok || r.error === NOT_IN_ASTRA ? t(what === "url" ? "urlCopied" : "tokenCopied") : t("copyFailed"));
  };
  const newToken = async () => {
    const r = await shortcutsBridge.newToken();
    if (r.ok) {
      refreshSetup();
      setScNote(t("tokenNew"));
    } else if (r.error !== NOT_IN_ASTRA) setScNote(t("copyFailed"));
  };
  /** The listener and its token: for `/push` or any of the iPhone's own. */
  const scOn = () => {
    const i = s().general.iphone;
    return s().features.shortcuts || !!(i && (i.focus || i.openOnPc || i.battery || i.siri || i.clipboard || i.reminders || i.notes || i.sendToPc));
  };
  const scState = () => {
    const v = sc();
    if (!scOn()) return { state: "off", text: t("scOff") };
    if (!v) return { state: "off", text: t("scStarting") };
    if (v.on) return { state: "on", text: t("scOn", { port: String(v.port) }) };
    return { state: "problem", text: t(`scError.${["network", "port", "keyStore"].includes(v.error ?? "") ? v.error : "network"}`) };
  };
  const copyLink = async () => {
    const r = await remoteBridge.copyLink();
    setRmNote(r.ok || r.error === NOT_IN_ASTRA ? t("rmCopied") : t("copyFailed"));
  };
  const newLink = async () => {
    const r = await remoteBridge.newSecret();
    if (r.ok) {
      refreshSetup();
      setRmNote(t("rmNew"));
    } else if (r.error !== NOT_IN_ASTRA) setRmNote(t("copyFailed"));
  };
  // «Avisos del PC en el iPhone», «Buscar mi iPhone», «Actividad en directo».
  const [push, setPush] = createSignal<PushStatus | null>(IS_TAURI ? null : { phones: 1, last: { atMs: Date.now() - 60_000, delivered: 1, error: null } });
  const [pushNote, setPushNote] = createSignal<string | null>(null);
  const lookPush = () => void pushBridge.status().then((v) => v && setPush(v));
  onMount(lookPush);
  const pp = (): PhonePush => s().general.phonePush ?? DEFAULT_PHONE_PUSH;
  const setPp = (patch: Partial<PhonePush>) => void props.store.update("general", { phonePush: { ...pp(), ...patch } });
  /** Web Push needs the island on the phone and HTTPS (a service worker needs a secure context). */
  const pushReady = () => s().features.remote && (s().general.remoteHttps ?? false);
  const pushWhy = (e: string) => t(`pushWhy.${["noPhone", "network", "https", "off", "tooMany", "gone", "keyStore"].includes(e) ? e : "other"}`, { why: e });
  const testPush = async () => {
    const r = await pushBridge.test();
    setPushNote(r.ok ? t("pushTested") : r.error === NOT_IN_ASTRA ? t("pushTested") : t("pushErr", { why: pushWhy(r.error) }));
    lookPush();
  };
  const forgetPush = async () => {
    const r = await pushBridge.forget();
    setPushNote(r.ok || r.error === NOT_IN_ASTRA ? t("pushForgot") : t("pushErr", { why: pushWhy(r.error) }));
    lookPush();
  };
  const pushPhones = () => {
    const v = push();
    if (!v || v.phones === 0) return t("pushPhonesNone");
    const n = t("pushPhonesN", { n: String(v.phones) });
    if (!v.last) return n;
    return `${n} · ${v.last.error && v.last.delivered === 0 ? t("pushLastErr", { why: pushWhy(v.last.error) }) : t("pushLastOk", { n: String(v.last.delivered) })}`;
  };
  const PUSH_KINDS = ["agent", "timer", "download", "call", "battery"] as const;
  const kindLabel: Record<(typeof PUSH_KINDS)[number], string> = { agent: "pushAgent", timer: "pushTimer", download: "pushDownload", call: "pushCall", battery: "pushBattery" };
  const [rmStep, setRmStep] = createSignal<"authority" | "link">("authority");
  // The page is long: four tabs (AirPods · iPhone · iCloud · Atajos), every
  // one in the page so the search finds its rows; a hit in a hidden one asks
  // for it (`astra-tab`, Settings.tsx `reveal`). `?tab=` in the preview.
  const TABS: Tab[] = ["airpods", "iphone", "icloud", "shortcuts"];
  const first = new URLSearchParams(location.search).get("tab") as Tab | null;
  const [tab, setTabNow] = createSignal<Tab>(lastTab ?? (first && TABS.includes(first) ? first : "airpods"));
  const setTab = (id: Tab) => {
    lastTab = id;
    setTabNow(id);
  };
  let panels!: HTMLDivElement;
  onMount(() => {
    const show = (e: Event) => {
      const id = (e.target as HTMLElement).closest<HTMLElement>("[data-tabpanel]")?.dataset.tabpanel as Tab | undefined;
      if (id && TABS.includes(id)) setTab(id);
    };
    panels.addEventListener("astra-tab", show);
    onCleanup(() => panels.removeEventListener("astra-tab", show));
  });
  /** «Mandar al PC» from the iPhone tab: its switch and steps are in Atajos. */
  const showSend = () => {
    setTab("shortcuts");
    requestAnimationFrame(() => {
      const el = document.getElementById("iph-send") ?? document.getElementById("iph-switches");
      el?.scrollIntoView({ behavior: document.documentElement.hasAttribute("data-reduced") ? "auto" : "smooth", block: "start" });
    });
  };
  const panel = (id: Tab, body: JSX.Element) => (
    <div class="apple-panel" data-tabpanel={id} hidden={tab() !== id} role="tabpanel" aria-label={t(`tab.${id}`)}>
      {body}
    </div>
  );
  const https = () => s().general.remoteHttps ?? false;
  /** With HTTPS: first the authority, then the link. */
  const rmShowsAuthority = () => https() && remote()?.secure === true && rmStep() === "authority";
  /** The link without its secret, to show. */
  const shownLink = () => (rmShowsAuthority() ? remote()?.authorityLink : remote()?.link?.split("#")[0]) ?? null;
  const rmQr = () => (rmShowsAuthority() ? remote()?.authorityQr : remote()?.qr) ?? null;
  /** Without `/push` on, only the token's code (the iPhone's own URLs are below). */
  const qrShown = () => (s().features.shortcuts ? qrOf() : "token");
  const qr = () => (qrShown() === "url" ? setup()?.urlQr : setup()?.tokenQr) ?? null;
  const names = (list: string[] | undefined) => (list && list.length > 0 ? list.join(", ") : null);
  const noiseText = () => {
    const n = noise();
    if (!IS_TAURI) return t("noiseNow", { name: "AirPods Pro de Jose", mode: props.store.catalog().t("sound.noiseMode.anc") });
    if (!n?.device) return t("noiseNone");
    if (!n.mode) return t("noiseWaiting", { name: n.device });
    return t("noiseNow", { name: n.device, mode: props.store.catalog().t(`sound.noiseMode.${n.mode}`) });
  };

  return (
    <Page title={t("title")} subtitle={t("subtitle")}>
      <div class="apple-tabs">
        <Segmented label={t("tabs")} value={tab()} options={TABS.map((id) => ({ value: id, label: t(`tab.${id}`) }))} onChange={setTab} />
      </div>
      <div class="apple-panels" ref={panels}>
        {panel(
          "airpods",
          <>
              <Group title={t("airpodsTitle")}>
                <Row label={t("airpods")} description={windows() ? t("airpodsHint") : t("windowsOnly")} info={t("airpodsInfo")} disabled={!windows()}>
                  <Toggle label={t("airpods")} checked={s().features.airpods && windows()} disabled={!windows()} onChange={(v) => setFeature("airpods", v)} />
                </Row>
                <Show when={windows()}>
                  <Row label={t("pairedAudio")} description={names(apple()?.audio) ?? t("pairedAudioNone")} />
                </Show>
                <Row label={t("pill")} description={windows() ? t("pillHint") : t("windowsOnly")} info={t("pillInfo")} disabled={!windows()}>
                  <Toggle label={t("pill")} checked={pillOn() && windows()} disabled={!windows()} onChange={(v) => void props.store.update("general", { airpodsPill: v })} />
                </Row>
                <Row label={t("ear")} description={t("earHint")} info={t("earInfo")}>
                  <Toggle label={t("ear")} checked={earOn()} onChange={(v) => void props.store.update("general", { airpodsEar: v })} />
                </Row>
                <Reveal when={earOn()}>
                  <Row label={t("earWhen")} description={t("earWhenHint")}>
                    <Segmented
                      label={t("earWhen")}
                      value={s().general.airpodsEarWhen ?? "oneOut"}
                      options={[
                        { value: "oneOut", label: t("earOneOut") },
                        { value: "bothOut", label: t("earBothOut") },
                      ]}
                      onChange={(v) => void props.store.update("general", { airpodsEarWhen: v })}
                    />
                  </Row>
                </Reveal>
                <Row label={t("noise")} description={linux() ? t("noiseHint") : t("noiseWindows")} info={t("noiseInfo")} disabled={!linux()}>
                  <span class="soon-badge apple-exp">{t("experimental")}</span>
                  <Toggle label={t("noise")} checked={noiseOn() && linux()} disabled={!linux()} onChange={(v) => void props.store.update("general", { airpodsNoise: v })} />
                </Row>
                <Reveal when={noiseOn() && linux()}>
                  <Row label={t("noiseState")} description={noiseText()}>
                    <span class="status" data-state={noise()?.mode || !IS_TAURI ? "on" : "off"}>
                      {noise()?.mode || !IS_TAURI ? props.store.catalog().t("sound.noise") : t("noiseNone")}
                    </span>
                  </Row>
                </Reveal>
              </Group>
              <Group title={t("smartTitle")} note={t("smartNote")}>
                <Row label={t("autoSwitch")} description={t("autoSwitchHint")} info={t("autoSwitchInfo")}>
                  <Toggle label={t("autoSwitch")} checked={switchOn()} onChange={(v) => void props.store.update("general", { airpodsSwitch: v })} />
                </Row>
                <Reveal when={switchOn()}>
                  <Row label={t("autoBack")} description={t("autoBackHint")}>
                    <Toggle label={t("autoBack")} checked={backOn()} onChange={(v) => void props.store.update("general", { airpodsSwitchBack: v })} />
                  </Row>
                  <Reveal when={backOn()}>
                    <Row label={t("autoBackMin")} description={t("autoBackMinHint")}>
                      <Segmented
                        label={t("autoBackMin")}
                        value={String(s().general.airpodsSwitchMinutes ?? 5)}
                        options={[1, 2, 5, 10, 15].map((m) => ({ value: String(m), label: t("autoBackMinutes", { count: m }) }))}
                        onChange={(v) => void props.store.update("general", { airpodsSwitchMinutes: Number(v) })}
                      />
                    </Row>
                  </Reveal>
                </Reveal>
                <Row label={t("loud")} description={windows() ? t("loudHint") : t("windowsOnly")} info={t("loudInfo")} disabled={!windows()}>
                  <Toggle label={t("loud")} checked={loudOn()} disabled={!windows()} onChange={(v) => void props.store.update("general", { airpodsLoud: v })} />
                </Row>
                <Reveal when={loudOn()}>
                  <Row label={t("loudLower")} description={t("loudLowerHint")}>
                    <Toggle label={t("loudLower")} checked={s().general.airpodsLoudLower ?? false} onChange={(v) => void props.store.update("general", { airpodsLoudLower: v })} />
                  </Row>
                  <Row label={t("loudWeek")} description={hearingText()}>
                    <span class="status" data-state={(hearing()?.percent ?? 0) >= 100 ? "problem" : "on"}>
                      {(hearing()?.percent ?? 0) >= 100 ? t("loudOver") : t("loudUnder")}
                    </span>
                  </Row>
                </Reveal>
                <Row label={t("leftBehind")} description={windows() ? t("leftBehindHint") : t("windowsOnly")} info={t("leftBehindInfo")} disabled={!windows()}>
                  <Toggle label={t("leftBehind")} checked={leftOn()} disabled={!windows()} onChange={(v) => void props.store.update("general", { airpodsLeft: v })} />
                </Row>
              </Group>
          </>,
        )}
        {panel(
          "iphone",
          <>
              <Group title={t("iphoneTitle")}>
                <Row label={t("notifications")} description={t("notificationsHint")} info={t("notificationsInfo")}>
                  <Button onClick={() => goToPage("notifications")}>{t("open")}</Button>
                </Row>
                <Row label={t("iphoneApps")} description={t("iphoneAppsHint")} info={t("iphoneAppsInfo")}>
                  <Toggle
                    label={t("iphoneApps")}
                    checked={s().notifications.iphoneApps ?? false}
                    onChange={(v) => void props.store.update("notifications", { iphoneApps: v })}
                  />
                </Row>
                <Row label={t("files")} description={t("filesHint")} info={t("filesInfo")}>
                  <Button onClick={() => goToPage("phone")}>{t("open")}</Button>
                </Row>
                <Row label={t("iphSendFrom")} description={t("iphSendFromHint")} info={t("iphSendInfo")}>
                  <Button onClick={() => showSend()}>{s().general.iphone?.sendToPc ? t("iphSendSee") : t("iphSendSetUp")}</Button>
                </Row>
              </Group>
              <Group title={t("lockTitle")} note={t("lockNote")}>
                <Row label={t("lock")} description={windows() ? t("lockHint") : t("windowsOnly")} info={t("lockInfo")} disabled={!windows()}>
                  <Toggle label={t("lock")} checked={lockOn() && windows()} disabled={!windows()} onChange={setLock} />
                </Row>
                <Show when={windows()}>
                  <Show
                    when={phones().length > 0}
                    fallback={
                      <Row label={t("pairedPhone")} description={t("pairedPhoneNone")}>
                        <Button onClick={() => void appleBridge.openWindows("bluetooth")}>{t("bluetooth")}</Button>
                      </Row>
                    }
                  >
                    <Row label={t("pairedPhone")} description={t("pairedPhoneHint")}>
                      <Select
                        label={t("pairedPhone")}
                        value={lockPhone()?.id ?? ""}
                        options={[...(lockPhone() ? [] : [{ value: "", label: t("lockPick") }]), ...phones().map((p) => ({ value: p.id, label: p.name }))]}
                        onChange={(id) => {
                          if (id) void props.store.update("general", { lockPhone: id });
                        }}
                      />
                    </Row>
                  </Show>
                  <Show when={lockOn()}>
                    <Row label={t("lockState")} description={lockStatus().text}>
                      <span class="status" data-state={lockStatus().state}>
                        {lockStatus().label}
                      </span>
                    </Row>
                  </Show>
                  <Row label={t("lockWindows")} description={apple()?.dynamicLock.enabled ? t("lockWindowsOn") : t("lockWindowsHint")}>
                    <Button onClick={() => void appleBridge.openWindows("dynamicLock")}>{t("open")}</Button>
                  </Row>
                  <Row label={t("wakeBack")} description={lockOn() ? t("wakeBackHint") : t("wakeBackNeedsLock")} info={t("wakeBackInfo")} disabled={!lockOn()}>
                    <Toggle label={t("wakeBack")} checked={lockOn() && (s().general.wakeBack ?? false)} disabled={!lockOn()} onChange={(v) => void props.store.update("general", { wakeBack: v })} />
                  </Row>
                  <Row label={t("welcome")} description={t("welcomeHint")} info={t("welcomeInfo")}>
                    <Toggle label={t("welcome")} checked={welcomeOn()} onChange={(v) => void props.store.update("general", { welcomeBack: v })} />
                  </Row>
                  <Reveal when={welcomeOn()}>
                    <Row label={t("welcomeMin")} description={t("welcomeMinHint")}>
                      <Select
                        label={t("welcomeMin")}
                        value={String(s().general.welcomeMinMinutes ?? 5)}
                        options={welcomeMinutes(s().general.welcomeMinMinutes ?? 5).map((n) => ({ value: String(n), label: t("welcomeMinOption", { n }) }))}
                        onChange={(v) => void props.store.update("general", { welcomeMinMinutes: Number(v) })}
                      />
                    </Row>
                    <Row label={t("welcomeOnlyAway")} description={onlyAway() && !lockOn() ? t("welcomeOnlyAwayNeedsLock") : t("welcomeOnlyAwayHint")}>
                      <Toggle label={t("welcomeOnlyAway")} checked={onlyAway()} onChange={(v) => void props.store.update("general", { welcomeOnlyAway: v })} />
                    </Row>
                    <Row label={t("welcomeName")} description={t("welcomeNameHint")}>
                      <input
                        class="field"
                        type="text"
                        maxLength={40}
                        placeholder={t("welcomeNamePlaceholder")}
                        aria-label={t("welcomeName")}
                        value={s().general.welcomeName ?? ""}
                        onChange={(e) => void props.store.update("general", { welcomeName: e.currentTarget.value.trim() })}
                        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                      />
                    </Row>
                  </Reveal>
                </Show>
              </Group>
              <Group title={t("rmTitle")} note={t("rmNote")}>
                <Row label={t("remote")} description={t("remoteHint")} info={t("remoteInfo")}>
                  <Toggle label={t("remote")} checked={s().features.remote} onChange={(v) => setFeature("remote", v)} />
                </Row>
                <Show when={s().features.remote}>
                  <Row label={t("rmHttps")} description={t("rmHttpsHint")} info={t("rmHttpsInfo")}>
                    <Toggle label={t("rmHttps")} checked={https()} onChange={(v) => void props.store.update("general", { remoteHttps: v })} />
                  </Row>
                  <div class="row apple-qr-row">
                    <div class="row-text">
                      <div class="row-label">{t("rmLink")}</div>
                      <Show when={https() && remote()?.secure}>
                        <Segmented
                          label={t("rmLink")}
                          value={rmStep()}
                          options={[
                            { value: "authority", label: t("rmStep1") },
                            { value: "link", label: t("rmStep2") },
                          ]}
                          onChange={setRmStep}
                        />
                      </Show>
                      <div class="row-description">
                        {!remote()?.link ? t("rmNone") : rmShowsAuthority() ? t("rmStep1Hint") : https() && remote()?.secure ? t("rmStep2Hint") : t("rmLinkHint")}
                      </div>
                      <Show when={shownLink()}>
                        <div class="row-description apple-link">{shownLink()}</div>
                      </Show>
                      <Show when={!rmShowsAuthority()}>
                        <div class="apple-buttons">
                          <Button onClick={() => void copyLink()} disabled={!remote()?.link}>
                            {t("copy")}
                          </Button>
                          <Button onClick={() => void newLink()}>{t("rmRenew")}</Button>
                        </div>
                      </Show>
                      <Show when={rmNote()}>
                        <div class="row-description">{rmNote()}</div>
                      </Show>
                    </div>
                    <Show when={rmQr()} fallback={<span class="apple-qr apple-qr-none">{t("qrNone")}</span>}>
                      {(q) => (
                        <svg class="apple-qr" viewBox={`-3 -3 ${q().size + 6} ${q().size + 6}`} role="img" aria-label={t("rmQr")} shape-rendering="crispEdges">
                          <rect x="-3" y="-3" width={q().size + 6} height={q().size + 6} fill="#fff" />
                          <path d={q().path} fill="#000" />
                        </svg>
                      )}
                    </Show>
                  </div>
                  <Row label={t("rmHow")} description={t("rmPalette")} />
                </Show>
              </Group>
              <Group title={t("pushTitle")} note={t("pushNote")}>
                <Row label={t("push")} description={pushReady() ? t("pushHint") : t("pushNeedsHttps")} info={t("pushInfo")} disabled={!pushReady()}>
                  <Toggle label={t("push")} checked={pp().on && pushReady()} disabled={!pushReady()} onChange={(v) => setPp({ on: v })} />
                </Row>
                <Reveal when={pp().on && pushReady()}>
                  <div class="live-repos apple-push-kinds">
                    <div class="live-repos-head">
                      <span>{t("pushWhich")}</span>
                    </div>
                    <p class="live-hint">{t("pushWhichHint")}</p>
                    <ul class="live-repo-list" role="list" aria-label={t("pushWhich")}>
                      <For each={PUSH_KINDS}>
                        {(k) => (
                          <li class="live-repo">
                            <label class="live-check">
                              <input type="checkbox" checked={pp()[k]} onChange={(e) => setPp({ [k]: e.currentTarget.checked } as Partial<PhonePush>)} />
                              <span>{t(kindLabel[k])}</span>
                            </label>
                          </li>
                        )}
                      </For>
                    </ul>
                  </div>
                </Reveal>
                <Row label={t("find")} description={t("findHint")} info={t("findInfo")} disabled={!pushReady()}>
                  <Toggle label={t("find")} checked={pp().find && pushReady()} disabled={!pushReady()} onChange={(v) => setPp({ find: v })} />
                </Row>
                <Reveal when={(pp().on || pp().find) && pushReady()}>
                  <Row label={t("pushPhones")} description={pushPhones()}>
                    <Button onClick={() => void testPush()} disabled={!push()?.phones}>
                      {t("pushTest")}
                    </Button>
                    <Button onClick={() => void forgetPush()} disabled={!push()?.phones}>
                      {t("pushForget")}
                    </Button>
                  </Row>
                  <Show when={pushNote()}>
                    <Row label={pushNote()!} />
                  </Show>
                </Reveal>
                <Row label={t("openFind")} description={t("findInfo")}>
                  <Button onClick={() => void integrationsBridge.openUrl(FIND_MY_URL)}>{t("open")}</Button>
                </Row>
                <Row label={t("live")} description={s().features.remote ? t("liveHint") : t("liveNeedsRemote")} info={t("liveInfo")} disabled={!s().features.remote}>
                  <Toggle
                    label={t("live")}
                    checked={(s().general.remoteLive ?? false) && s().features.remote}
                    disabled={!s().features.remote}
                    onChange={(v) => void props.store.update("general", { remoteLive: v })}
                  />
                </Row>
              </Group>
          </>,
        )}
        {panel(
          "icloud",
          <>
              <IcloudGroups store={props.store} />
          </>,
        )}
        {panel(
          "shortcuts",
          <>
              <Group title={t("scTitle")} note={t("scNote")}>
                <Row label={t("shortcuts")} description={t("shortcutsHint")} info={t("shortcutsInfo")}>
                  <Toggle label={t("shortcuts")} checked={s().features.shortcuts} onChange={(v) => setFeature("shortcuts", v)} />
                </Row>
                <Show when={scOn()}>
                  <Row label={t("scState")} description={scState().text}>
                    <span class="status" data-state={scState().state}>
                      {scState().state === "on" ? t("scListening") : scState().state === "problem" ? t("scProblem") : t("scStopped")}
                    </span>
                  </Row>
                  <Show when={sc()?.on}>
                    <Show when={s().features.shortcuts}>
                      <Row label={t("url")} description={setup()?.url ?? "—"}>
                        <Button onClick={() => void copy("url")}>{t("copy")}</Button>
                      </Row>
                    </Show>
                    <Row label={t("token")} description={maskToken(setup()?.token ?? null)} info={t("tokenInfo")}>
                      <Button onClick={() => void copy("token")}>{t("copy")}</Button>
                      <Button onClick={() => void newToken()}>{t("tokenRenew")}</Button>
                    </Row>
                    <Show when={scNote()}>
                      <Row label={scNote()!} />
                    </Show>
                    <div class="row apple-qr-row">
                      <div class="row-text">
                        <div class="row-label">{t("qr")}</div>
                        <div class="row-description">{t("qrHint")}</div>
                        <Show when={s().features.shortcuts}>
                          <Segmented
                            label={t("qr")}
                            value={qrOf()}
                            options={[
                              { value: "url", label: t("url") },
                              { value: "token", label: t("token") },
                            ]}
                            onChange={setQrOf}
                          />
                        </Show>
                      </div>
                      <Show when={qr()} fallback={<span class="apple-qr apple-qr-none">{t("qrNone")}</span>}>
                        {(q) => (
                          <svg class="apple-qr" viewBox={`-3 -3 ${q().size + 6} ${q().size + 6}`} role="img" aria-label={t(qrShown() === "url" ? "qrUrl" : "qrToken")} shape-rendering="crispEdges">
                            <rect x="-3" y="-3" width={q().size + 6} height={q().size + 6} fill="#fff" />
                            <path d={q().path} fill="#000" />
                          </svg>
                        )}
                      </Show>
                    </div>
                  </Show>
                </Show>
              </Group>
              <HowTo title={t("howTitle")}>
                <For each={[1, 2, 3, 4, 5, 6]}>{(n) => <Row label={t(`how${n}`)} description={t(`how${n}Hint`)} />}</For>
              </HowTo>

              <IphoneSection store={props.store} base={() => (sc()?.on ? (setup()?.base ?? null) : null)} />
              <SiriSection store={props.store} base={() => (sc()?.on ? (setup()?.base ?? null) : null)} />
          </>,
        )}
      </div>
    </Page>
  );
}
