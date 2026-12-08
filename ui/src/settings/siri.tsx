// Settings › iPhone › Atajos › «Más desde el iPhone» (crates/astra-app/src/
// siri.rs and iphone_sync.rs): four switches on the Shortcuts listener and
// its token, each off until switched on —
// - «Oye Siri» y el Apple Watch: `/do` with a fixed list of actions, each
//   with its own switch, its body to paste and the phrase to name the
//   Shortcut by (that name is what you say to Siri; «Mostrar en el Apple
//   Watch» runs it from the watch too);
// - the clipboard both ways (`/clipboard`, `/clipboard/get`);
// - the iPhone's Reminders (`/reminders`, from a personal automation): when
//   they last came and how many are open;
// - notes for the iPhone's Notes (`/notes/pending`, `/notes/done`): how many
//   wait, and emptying the queue.
// Each with its URL, «Copiar URL» and the steps, the action names as
// Spanish iOS writes them.

import { createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import {
  DEFAULT_IPHONE,
  iphoneBridge,
  IS_TAURI,
  NOT_IN_ASTRA,
  on,
  shortcutsBridge,
  SIRI_ACTIONS,
  type IphoneSettings,
  type IphoneStatus,
  type ShortcutPath,
  type SiriActionId,
} from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { openReminders, sampleReminders } from "../state/iphone";
import { Button, Group, HowTo, Row, Toggle } from "./controls";
import type { SettingsStore } from "./store";

const PATHS: Record<ShortcutPath, string> = {
  do: "/do",
  clipboard: "/clipboard",
  clipboardGet: "/clipboard/get",
  reminders: "/reminders",
  notesPending: "/notes/pending",
  notesDone: "/notes/done",
};
/** How many steps each «Cómo crear el atajo» has. */
const STEPS: Record<"Siri" | "ClipTo" | "ClipFrom" | "Reminders" | "Notes", number> = { Siri: 6, ClipTo: 5, ClipFrom: 4, Reminders: 6, Notes: 6 };

/** A volume level as a body shows it. */
const bodyOf = (a: SiriActionId) => (a === "volumeSet" ? `{"action":"${a}","value":40}` : `{"action":"${a}"}`);

export function SiriSection(props: { store: SettingsStore; base: () => string | null }): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.apple.${k}`, a);
  const c = () => props.store.catalog();
  const iph = (): IphoneSettings => ({ ...DEFAULT_IPHONE, ...props.store.snap()!.general.iphone });
  const set = (patch: Partial<IphoneSettings>) => void props.store.update("general", { iphone: { ...iph(), ...patch } });

  const preview: IphoneStatus = { battery: null, focus: null, reminders: sampleReminders(), remindersAt: Date.now() - 25 * 60_000, notesPending: 2, notesOldest: Date.now() - 8 * 60_000 };
  const [status, setStatus] = createSignal<IphoneStatus | null>(IS_TAURI ? null : preview);
  const [note, setNote] = createSignal<{ which: string; text: string } | null>(null);
  onMount(() => {
    void iphoneBridge.status().then((v) => v && setStatus(v));
    const off = on<IphoneStatus>("astra://iphone", setStatus);
    onCleanup(() => void off.then((f) => f()));
  });

  const url = (p: ShortcutPath) => (props.base() ? `${props.base()}${PATHS[p]}` : null);
  const copy = async (what: ShortcutPath | `body:${SiriActionId}`, which: string, done: string) => {
    const r = await shortcutsBridge.copySetup(what);
    setNote({ which, text: r.ok || r.error === NOT_IN_ASTRA ? done : t("copyFailed") });
  };
  const toggleAction = (a: SiriActionId, on: boolean) => {
    const now = new Set(iph().siriActions);
    if (on) now.add(a);
    else now.delete(a);
    set({ siriActions: SIRI_ACTIONS.filter((x) => now.has(x)) });
  };

  const UrlRow = (p: { path: ShortcutPath; label?: string }) => (
    <>
      <Row label={p.label ?? t("iphUrl")} description={url(p.path) ?? t("iphNoUrl")}>
        <Button onClick={() => void copy(p.path, p.path, t("iphCopied"))} disabled={!url(p.path)}>
          {t("iphCopyUrl")}
        </Button>
      </Row>
      <Show when={note()?.which === p.path}>
        <Row label={note()!.text} />
      </Show>
    </>
  );
  const Steps = (p: { which: keyof typeof STEPS; title?: string }) => (
    <HowTo title={p.title ?? t("iphHow")}>
      <ol class="iph-steps">
        <For each={Array.from({ length: STEPS[p.which] }, (_, i) => i + 1)}>{(n) => <li style={{ "--i": String(n) }}>{t(`sir${p.which}Step${n}`)}</li>}</For>
      </ol>
    </HowTo>
  );
  const remindersLine = () => {
    const s = status();
    if (!s?.remindersAt) return t("sirRemindersNone");
    const open = openReminders(s.reminders ?? []).length;
    return t("sirRemindersLast", { count: open, ago: c().ago(s.remindersAt) });
  };
  const queueLine = () => {
    const s = status();
    const n = s?.notesPending ?? 0;
    if (n === 0 || !s?.notesOldest) return t("sirNotesEmpty");
    return t("sirNotesWaiting", { count: n, ago: c().ago(s.notesOldest) });
  };
  const clearQueue = async () => {
    const r = await iphoneBridge.notesClear();
    if (!IS_TAURI || (!r.ok && r.error === NOT_IN_ASTRA)) setStatus((s) => (s ? { ...s, notesPending: 0, notesOldest: null } : s));
  };

  return (
    <>
      <Group title={t("sirTitle")} note={t("sirNote")}>
        <Row label={t("sirSiri")} description={t("sirSiriHint")} info={t("sirSiriInfo")}>
          <Toggle label={t("sirSiri")} checked={iph().siri} onChange={(v) => set({ siri: v })} />
        </Row>
        <Row label={t("sirClip")} description={t("sirClipHint")} info={t("sirClipInfo")}>
          <Toggle label={t("sirClip")} checked={iph().clipboard} onChange={(v) => set({ clipboard: v })} />
        </Row>
        <Row label={t("sirReminders")} description={t("sirRemindersHint")} info={t("sirRemindersInfo")}>
          <Toggle label={t("sirReminders")} checked={iph().reminders} onChange={(v) => set({ reminders: v })} />
        </Row>
        <Row label={t("sirNotes")} description={t("sirNotesHint")} info={t("sirNotesInfo")}>
          <Toggle label={t("sirNotes")} checked={iph().notes} onChange={(v) => set({ notes: v })} />
        </Row>
      </Group>

      <Show when={iph().siri}>
        <Group title={t("sirSiri")}>
          <UrlRow path="do" />
          <Row label={t("sirActions")} description={t("sirActionsHint")} />
        </Group>
        {/* 22 actions with their bodies: folded, so the tab stays short. */}
        <HowTo title={t("sirActionsList", { on: String(iph().siriActions.length), all: String(SIRI_ACTIONS.length) })}>
            <For each={[...SIRI_ACTIONS]}>
              {(a, i) => (
                <div class="row sir-action" style={{ "--i": String(i()) }} data-off={iph().siriActions.includes(a) ? undefined : ""}>
                  <div class="row-text">
                    <div class="row-label">{c().t(`siri.action.${a}`)}</div>
                    <div class="row-description">
                      <span class="sir-phrase">«{c().t(`siri.phrase.${a}`)}»</span> <code class="sir-body">{bodyOf(a)}</code>
                    </div>
                    <Show when={note()?.which === `body:${a}`}>
                      <div class="row-description sir-copied">{note()!.text}</div>
                    </Show>
                  </div>
                  <Button onClick={() => void copy(`body:${a}`, `body:${a}`, t("sirBodyCopied"))} label={t("sirCopyBodyOf", { action: c().t(`siri.action.${a}`) })}>
                    {t("sirCopyBody")}
                  </Button>
                  <Toggle label={c().t(`siri.action.${a}`)} checked={iph().siriActions.includes(a)} onChange={(v) => toggleAction(a, v)} />
                </div>
              )}
            </For>
        </HowTo>
        <Steps which="Siri" />
      </Show>

      <Show when={iph().clipboard}>
        <Group title={t("sirClip")}>
          <UrlRow path="clipboard" label={t("sirClipToUrl")} />
          <UrlRow path="clipboardGet" label={t("sirClipFromUrl")} />
        </Group>
        <Steps which="ClipTo" title={t("sirClipToHow")} />
        <Steps which="ClipFrom" title={t("sirClipFromHow")} />
      </Show>

      <Show when={iph().reminders}>
        <Group title={t("sirReminders")}>
          <UrlRow path="reminders" />
          <Row label={t("sirRemindersState")} description={remindersLine()} />
        </Group>
        <Steps which="Reminders" />
      </Show>

      <Show when={iph().notes}>
        <Group title={t("sirNotes")}>
          <UrlRow path="notesPending" label={t("sirNotesPendingUrl")} />
          <UrlRow path="notesDone" label={t("sirNotesDoneUrl")} />
          <Row label={t("sirNotesQueue")} description={queueLine()}>
            <Button onClick={() => void clearQueue()} disabled={(status()?.notesPending ?? 0) === 0}>
              {t("sirNotesClear")}
            </Button>
          </Row>
        </Group>
        <Steps which="Notes" />
      </Show>
    </>
  );
}
