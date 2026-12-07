// Settings › iPhone › «Del iPhone al PC» (crates/astra-app/src/iphone.rs):
// three switches on the Shortcuts listener, each with the URL to paste in
// the Shortcut, a «Copiar URL» button and the steps to make it on the iPhone
// (the action names as Spanish iOS writes them):
// - the iPhone's Focus → Do not disturb or a mode, with the table of what
//   each Focus does (by its name);
// - «Abrir en el PC» from the share sheet;
// - the iPhone's battery, its last reading and the low-battery threshold;
// - «Mandar al PC» (crates/astra-app/src/upload.rs): photos, videos and files
//   from the share sheet, with the folder they land in («Elegir carpeta…»,
//   «Abrir carpeta»), the size cap and what happens to programs.

import { createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import {
  DEFAULT_IPHONE,
  iphoneBridge,
  IS_TAURI,
  NOT_IN_ASTRA,
  on,
  shortcutsBridge,
  type FocusAction,
  type IphoneSettings,
  type IphoneStatus,
} from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { sameFocus, withRule } from "../state/iphone";
import { Button, Group, HowTo, Row, Select, Toggle } from "./controls";
import type { SettingsStore } from "./store";

type Which = "focus" | "open" | "battery" | "upload";
const PATHS: Record<Which, string> = { focus: "/focus", open: "/open", battery: "/battery", upload: "/upload" };
/** Settings' size caps, MB (crates/astra-core/src/upload.rs `MAX_MB_CHOICES`). */
const MAX_MB = [50, 100, 200, 500, 1000, 2000];
const ACTIONS: FocusAction[] = ["nothing", "dnd", "work", "game", "night"];
const LOWS = [10, 15, 20, 25, 30, 40, 50];
const STEPS = [1, 2, 3, 4, 5];
const SEND_STEPS = [1, 2, 3, 4, 5, 6];

/** The browser preview: a reading twelve minutes old, Trabajo followed. */
const PREVIEW_STATUS: IphoneStatus = {
  battery: { percent: 64, charging: true, at: Date.now() - 12 * 60_000 },
  focus: "trabajo",
  uploadFolder: "C:\\Users\\Jose\\Downloads\\ASTRA del iPhone",
};

export function IphoneSection(props: { store: SettingsStore; base: () => string | null }): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.apple.${k}`, a);
  const c = () => props.store.catalog();
  const iph = (): IphoneSettings => props.store.snap()!.general.iphone ?? DEFAULT_IPHONE;
  const set = (patch: Partial<IphoneSettings>) => void props.store.update("general", { iphone: { ...iph(), ...patch } });
  const modesOn = () => props.store.snap()!.personality.modes;

  const [status, setStatus] = createSignal<IphoneStatus | null>(IS_TAURI ? null : PREVIEW_STATUS);
  const [note, setNote] = createSignal<{ which: Which; text: string } | null>(null);
  const [name, setName] = createSignal("");
  const [action, setAction] = createSignal<FocusAction>("dnd");
  onMount(() => {
    void iphoneBridge.status().then((v) => v && setStatus(v));
    const off = on<IphoneStatus>("astra://iphone", setStatus);
    onCleanup(() => void off.then((f) => f()));
  });

  const url = (w: Which) => (props.base() ? `${props.base()}${PATHS[w]}` : null);
  const copy = async (w: Which) => {
    const r = await shortcutsBridge.copySetup(w);
    setNote({ which: w, text: r.ok || r.error === NOT_IN_ASTRA ? t("iphCopied") : t("copyFailed") });
  };
  const actionOptions = () => ACTIONS.map((a) => ({ value: a, label: t(`iphAction.${a}`) }));
  const add = () => {
    const next = withRule(iph().focusRules, { name: name(), action: action() });
    if (next === iph().focusRules) return;
    set({ focusRules: next });
    setName("");
  };
  const lastReading = () => {
    const b = status()?.battery;
    if (!b) return t("iphLastNone");
    const level = c().percent(b.percent);
    const ago = c().ago(b.at);
    return b.charging ? t("iphLastCharging", { level, ago }) : t("iphLastText", { level, ago });
  };
  const following = () => {
    const f = status()?.focus;
    if (!f) return null;
    const rule = iph().focusRules.find((r) => sameFocus(r.name, f));
    return rule?.name ?? f.charAt(0).toUpperCase() + f.slice(1);
  };

  /** The URL to paste in the Shortcut, with «Copiar URL». */
  const UrlRow = (p: { which: Which }) => (
    <>
      <Row label={t("iphUrl")} description={url(p.which) ?? t("iphNoUrl")}>
        <Button onClick={() => void copy(p.which)} disabled={!url(p.which)}>
          {t("iphCopyUrl")}
        </Button>
      </Row>
      <Show when={note()?.which === p.which}>
        <Row label={note()!.text} />
      </Show>
    </>
  );
  const Steps = (p: { which: "Focus" | "Open" | "Battery" | "Send" }) => (
    <HowTo title={t("iphHow")}>
      <ol class="iph-steps">
        <For each={p.which === "Send" ? SEND_STEPS : STEPS}>{(n) => <li style={{ "--i": String(n) }}>{t(`iph${p.which}Step${n}`)}</li>}</For>
      </ol>
    </HowTo>
  );
  const [folderNote, setFolderNote] = createSignal<string | null>(null);
  const pickFolder = async () => {
    const r = await iphoneBridge.uploadPick();
    if (r.ok) {
      if (r.value) setStatus((v) => (v ? { ...v, uploadFolder: r.value } : v));
      setFolderNote(null);
    } else if (r.error !== NOT_IN_ASTRA) setFolderNote(t("iphSendFolderFailed"));
  };
  const openFolder = async () => {
    const r = await iphoneBridge.uploadOpen();
    if (!r.ok && r.error !== NOT_IN_ASTRA) setFolderNote(t("iphSendFolderFailed"));
  };
  const maxOptions = () =>
    [...new Set([...MAX_MB, iph().uploadMaxMb ?? 200])]
      .sort((a, b) => a - b)
      .map((n) => ({ value: String(n), label: c().bytes(n * 1024 * 1024) }));

  return (
    <>
      <div id="iph-switches">
      <Group title={t("iphTitle")} note={t("iphNote")}>
        <Row label={t("iphFocus")} description={t("iphFocusHint")} info={t("iphFocusInfo")}>
          <Toggle label={t("iphFocus")} checked={iph().focus} onChange={(v) => set({ focus: v })} />
        </Row>
        <Row label={t("iphOpen")} description={t("iphOpenHint")} info={t("iphOpenInfo")}>
          <Toggle label={t("iphOpen")} checked={iph().openOnPc} onChange={(v) => set({ openOnPc: v })} />
        </Row>
        <Row label={t("iphBattery")} description={t("iphBatteryHint")} info={t("iphBatteryInfo")}>
          <Toggle label={t("iphBattery")} checked={iph().battery} onChange={(v) => set({ battery: v })} />
        </Row>
        <Row label={t("iphSend")} description={t("iphSendHint")} info={t("iphSendInfo")}>
          <Toggle label={t("iphSend")} checked={iph().sendToPc ?? false} onChange={(v) => set({ sendToPc: v })} />
        </Row>
      </Group>
      </div>

      <Show when={iph().focus}>
        <Group title={t("iphFocus")}>
          <UrlRow which="focus" />
          <Show when={!modesOn()}>
            <Row label={t("iphModesOff")} />
          </Show>
          <Show when={following()}>{(f) => <Row label={t("iphFocusNow", { focus: f() })} />}</Show>
          <div class="row iph-map-head">
            <div class="row-text">
              <div class="row-label">{t("iphFocusMap")}</div>
              <div class="row-description">{t("iphFocusMapHint")}</div>
            </div>
          </div>
          <For each={iph().focusRules}>
            {(rule, i) => (
              <div class="row iph-rule">
                <span class="iph-rule-name">{rule.name}</span>
                <Select
                  label={rule.name}
                  value={rule.action}
                  options={actionOptions()}
                  onChange={(a) => set({ focusRules: iph().focusRules.map((r, k) => (k === i() ? { ...r, action: a } : r)) })}
                />
                <button type="button" class="iph-remove" aria-label={t("iphFocusRemove", { name: rule.name })} title={t("iphFocusRemove", { name: rule.name })} onClick={() => set({ focusRules: iph().focusRules.filter((_, k) => k !== i()) })}>
                  <svg viewBox="0 0 12 12" aria-hidden="true">
                    <path d="M3 3l6 6M9 3l-6 6" />
                  </svg>
                </button>
              </div>
            )}
          </For>
          <div class="row iph-rule iph-add">
            <input class="field" type="text" maxLength={40} placeholder={t("iphFocusName")} aria-label={t("iphFocusName")} value={name()} onInput={(e) => setName(e.currentTarget.value)} onKeyDown={(e) => e.key === "Enter" && add()} />
            <Select label={t("iphFocusName")} value={action()} options={actionOptions()} onChange={setAction} />
            <Button kind="primary" disabled={withRule(iph().focusRules, { name: name(), action: action() }) === iph().focusRules} onClick={add}>
              {t("iphFocusAdd")}
            </Button>
          </div>
        </Group>
        <Steps which="Focus" />
      </Show>

      <Show when={iph().openOnPc}>
        <Group title={t("iphOpen")}>
          <UrlRow which="open" />
        </Group>
        <Steps which="Open" />
      </Show>

      <Show when={iph().battery}>
        <Group title={t("iphBattery")}>
          <UrlRow which="battery" />
          <Row label={t("iphLow")} description={t("iphLowHint")}>
            <Select
              label={t("iphLow")}
              value={String(iph().lowBattery)}
              options={[...new Set([...LOWS, iph().lowBattery])].sort((a, b) => a - b).map((n) => ({ value: String(n), label: c().percent(n) }))}
              onChange={(v) => set({ lowBattery: Number(v) })}
            />
          </Row>
          <Row label={t("iphLast")} description={lastReading()} />
        </Group>
        <Steps which="Battery" />
      </Show>

      <Show when={iph().sendToPc}>
        <div id="iph-send">
          <Group title={t("iphSend")}>
            <UrlRow which="upload" />
            <Row label={t("iphSendFolder")} description={status()?.uploadFolder ?? t("iphSendFolderDefault")}>
              <Button onClick={() => void pickFolder()}>{t("iphSendPick")}</Button>
              <Button onClick={() => void openFolder()}>{t("iphSendOpen")}</Button>
            </Row>
            <Show when={folderNote()}>
              <Row label={folderNote()!} />
            </Show>
            <Row label={t("iphSendMax")} description={t("iphSendMaxHint")}>
              <Select label={t("iphSendMax")} value={String(iph().uploadMaxMb ?? 200)} options={maxOptions()} onChange={(v) => set({ uploadMaxMb: Number(v) })} />
            </Row>
            <Row label={t("iphSendPrograms")} description={t("iphSendProgramsHint")} />
          </Group>
          <Steps which="Send" />
        </div>
      </Show>
    </>
  );
}
