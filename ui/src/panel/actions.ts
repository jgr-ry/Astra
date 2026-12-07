// The command palette's actions: pure (no JSX), so which ones show is tested.

import { clipboardBridge, settingsBridge, type AstraMode, type FeaturesConfig, type HomeAction, type HomeTile, type IphoneReminder, type NoiseMode, type NoiseStatus, type SoundOutput } from "../shared/bridge";
import { homePaletteItems } from "../state/home";
import { shownModes, usable } from "../state/noise";
import { otherOutputs } from "../state/output";
import { inEveryLanguage, type Catalog } from "../shared/i18n";

const SPEAKER_GLYPH = "M4 9v6h4l5 4V5L8 9ZM16 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12";

/** The outputs' glyphs (24×24 strokes), shared with the Sound page. */
export const OUTPUT_GLYPH: Record<SoundOutput["kind"], string> = {
  speakers: SPEAKER_GLYPH,
  headphones: "M4.5 15v-3a7.5 7.5 0 0 1 15 0v3M4.5 14.5h2.5v5H6a1.5 1.5 0 0 1-1.5-1.5ZM19.5 14.5H17v5h1a1.5 1.5 0 0 0 1.5-1.5Z",
  display: "M4 5.5h16v10H4ZM9 19.5h6M12 15.5v4",
  other: SPEAKER_GLYPH,
};

/** The AirPods' listening modes' glyphs (24×24 strokes), shared with the Sound page. */
export const NOISE_ICON: Record<NoiseMode, string> = {
  off: "M12 4.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15ZM6.7 17.3 17.3 6.7",
  anc: "M12 4.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15ZM12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z",
  transparency: "M12 4.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15ZM8.5 12h7M12 8.5v7",
  adaptive: "M12 4.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15ZM8 12.5c1.3-2.6 2.7-2.6 4 0s2.7 2.6 4 0",
};

export interface PaletteAction {
  id: string;
  label: string;
  /** Extra words that find it. */
  keywords?: string;
  icon: string;
  /** The page of ASTRA Settings it opens, if that is what it does (the
   *  palette then does not list that page again). */
  page?: string;
  run: () => void;
}

/** The actions the palette offers, given what is going on. Search words come
 *  from the catalogue (`palette.keywords.<id>`), so each language finds its own. */
export function buildActions(
  catalog: Catalog,
  ctx: {
    features: FeaturesConfig;
    hasMedia: boolean;
    playing: boolean;
    media: (a: "toggle" | "next" | "previous") => void;
    dnd: boolean;
    setDnd: (on: boolean) => void;
    newChat: () => void;
    agentSession: string | null;
    /** Set when the system lets ASTRA bring a terminal to the front. */
    openTerminal?: (id: string) => void;
    /** Set when VS Code is installed. */
    openEditor?: (id: string) => void;
    quit: () => void;
    close: () => void;
    /** The timer (its page shows what it does). */
    timer?: {
      state: "idle" | "running" | "paused";
      start: (seconds: number) => void;
      pause: () => void;
      resume: () => void;
      stop: () => void;
      /** Shows the timer's page. */
      show: () => void;
    };
    /** Opens the quick note, ready to type. */
    note?: () => void;
    /** Opens the reminders' field (under the timer), ready to type. */
    reminder?: () => void;
    /** Choose a part of the screen to capture (when it can be done here). */
    snip?: () => void;
    /** «¿Qué hay en pantalla?»: the screen into the chat with a question. */
    screen?: () => void;
    /** Record the screen (when it can be done here): start, or stop the one going on. */
    record?: { recording: boolean; toggle: () => void };
    /** The one-touch modes (when they are on): the one on now, and switching. */
    modes?: { current: AstraMode; set: (m: AstraMode) => void };
    /** «Mandar al móvil»: the clipboard to the island on the phone (when on). */
    sendPhone?: () => void;
    /** «Buscar mi iPhone»: a notification with sound on the iPhone (when its switch is on). */
    findPhone?: () => void;
    /** «Abrir Buscar»: icloud.com/find, which rings it even on silent. */
    openFind?: () => void;
    /** The smart home's tiles (when on and set up), and doing something to one. */
    home?: { tiles: HomeTile[]; act: (t: HomeTile, a: HomeAction) => void };
    /** "Salida de sonido": the outputs (the current one marked), and choosing one. */
    outputs?: { list: SoundOutput[]; choose: (id: string) => void };
    /** The AirPods' listening mode, where it can be set now (experimental). */
    noise?: { status: NoiseStatus; set: (m: NoiseMode) => void };
    /** «Nota para el iPhone»: the quick note waits for the iPhone's Notes
     *  (when that is on and the note has text). */
    noteToIphone?: () => void;
    /** The iPhone's reminders not done (read-only: they open Today), with
     *  when each is due as words ("hoy 17:30"). */
    iphoneReminders?: { list: IphoneReminder[]; when: (r: IphoneReminder) => string; show: () => void };
  },
): PaletteAction[] {
  const t = (k: string) => catalog.t(`palette.actions.${k}`);
  // The keywords in every language ASTRA speaks, the interface's first.
  const words = (k: string) => [catalog.t(`palette.keywords.${k}`), ...inEveryLanguage(`palette.keywords.${k}`)].filter((w, i, all) => all.indexOf(w) === i).join(" ");
  const after = (f: () => void) => () => {
    f();
    ctx.close();
  };
  const f = ctx.features;
  const list: PaletteAction[] = [];
  if (f.media && ctx.hasMedia) {
    list.push(
      {
        id: "media-toggle",
        label: ctx.playing ? t("pause") : t("play"),
        keywords: words("media"),
        icon: ctx.playing ? "M8 5h3v14H8ZM13 5h3v14h-3Z" : "M8 5.5v13l10-6.5Z",
        run: () => ctx.media("toggle"),
      },
      { id: "media-next", label: t("next"), keywords: words("media"), icon: "M6 6l8 6-8 6ZM16 6h2v12h-2Z", run: () => ctx.media("next") },
      { id: "media-prev", label: t("previous"), keywords: words("media"), icon: "M18 6l-8 6 8 6ZM6 6h2v12H6Z", run: () => ctx.media("previous") },
    );
  }
  if (f.agents && ctx.agentSession) {
    const id = ctx.agentSession;
    const openTerminal = ctx.openTerminal;
    if (openTerminal) {
      list.push({ id: "agent-terminal", label: t("terminal"), keywords: words("terminal"), icon: "M5 7l4 5-4 5M11 17h8", run: after(() => openTerminal(id)) });
    }
    const openEditor = ctx.openEditor;
    if (openEditor) {
      list.push({ id: "agent-editor", label: t("editor"), keywords: words("editor"), icon: "M9 7 4 12l5 5M15 7l5 5-5 5", run: after(() => openEditor(id)) });
    }
  }
  list.push({
    id: "dnd",
    label: ctx.dnd ? t("dndOff") : t("dndOn"),
    keywords: words("dnd"),
    icon: "M15 3.5a8.5 8.5 0 1 0 5.5 15A7 7 0 0 1 15 3.5Z",
    run: after(() => ctx.setDnd(!ctx.dnd)),
  });
  const modes = ctx.modes;
  if (modes) {
    const glyph: Record<AstraMode, string> = {
      work: "M4.5 8.5h15v10.5h-15ZM9 8.5V5.5h6v3M4.5 13h15",
      game: "M8 8h8a4.2 4.2 0 0 1 4.1 5.1l-.7 3a1.9 1.9 0 0 1-3.2.9L14.6 15H9.4l-1.6 2a1.9 1.9 0 0 1-3.2-.9l-.7-3A4.2 4.2 0 0 1 8 8ZM8.3 10.6v3M6.8 12.1h3",
      night: "M18.6 14.8A7.2 7.2 0 0 1 9.2 5.4a7.2 7.2 0 1 0 9.4 9.4Z",
      normal: "M12 4l1.6 4.9L18.5 10l-4.9 1.6L12 16.5l-1.6-4.9L5.5 10l4.9-1.1Z",
    };
    // Every mode but the one on ("Normal" only while another is on).
    for (const m of ["work", "game", "night", "normal"] as AstraMode[]) {
      if (m === modes.current) continue;
      list.push({ id: `mode-${m}`, label: t(`mode.${m}`), keywords: words("mode"), icon: glyph[m], run: after(() => modes.set(m)) });
    }
  }
  // Where the sound goes: "Sonido por AirPods Pro", one per output but the one in use.
  const outputs = ctx.outputs;
  if (f.output && outputs) {
    for (const o of otherOutputs(outputs.list)) {
      list.push({
        id: `output:${o.id}`,
        label: catalog.t("palette.actions.output", { name: o.name }),
        keywords: `${words("output")} ${o.name}`,
        icon: OUTPUT_GLYPH[o.kind],
        run: after(() => outputs.choose(o.id)),
      });
    }
  }
  // The AirPods' listening mode: "Cancelación de ruido", "Transparencia"… — every one but the one on.
  const noise = ctx.noise;
  if (noise && usable(noise.status)) {
    for (const m of shownModes(noise.status)) {
      if (m === noise.status.mode) continue;
      list.push({
        id: `noise:${m}`,
        label: catalog.t(`palette.actions.noise.${m}`),
        keywords: `${words("noise")} ${noise.status.device ?? ""}`,
        icon: NOISE_ICON[m],
        run: after(() => noise.set(m)),
      });
    }
  }
  // The smart home: "Encender Luz salón", "Activar Noche", "Cerrar Persiana".
  const home = ctx.home;
  if (home) {
    const icon: Record<string, string> = {
      light: "M9 18h6M10 21h4M12 3a6 6 0 0 0-3.6 10.8c.7.6 1.1 1.3 1.1 2.2h5c0-.9.4-1.6 1.1-2.2A6 6 0 0 0 12 3Z",
      switch: "M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0ZM12 17v4",
      fan: "M12 12c-1-4 0-8 3-8s3 4-3 8Zm0 0c4-1 8 0 8 3s-4 3-8-3Zm0 0c1 4 0 8-3 8s-3-4 3-8Zm0 0c-4 1-8 0-8-3s4-3 8 3Z",
      cover: "M4.5 4h15M5.5 4v16M18.5 4v16M5.5 8h13M5.5 12h13M5.5 16h13",
      climate: "M10 4a2 2 0 0 1 4 0v9.5a4 4 0 1 1-4 0ZM12 10v6",
      scene: "M12 3.5l1.9 4.6 4.6 1.9-4.6 1.9L12 16.5l-1.9-4.6L5.5 10l4.6-1.9Z",
      script: "M8 5.5v13l10-6.5Z",
    };
    for (const item of homePaletteItems(home.tiles, (k, a) => catalog.t(`palette.actions.home.${k}`, a))) {
      list.push({
        id: item.id,
        label: item.label,
        keywords: `${words("home")} ${item.tile.name}`,
        icon: icon[item.tile.kind] ?? icon.switch,
        run: after(() => home.act(item.tile, item.action)),
      });
    }
  }
  if (f.chat) list.push({ id: "new-chat", label: t("newChat"), keywords: words("chat"), icon: "M12 5v14M5 12h14", run: ctx.newChat });
  const tm = ctx.timer;
  if (tm) {
    const ring = "M12 7v5l3 2M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17Z";
    const then = (f: () => void) => () => {
      f();
      tm.show();
    };
    if (tm.state === "idle") {
      for (const m of [5, 10, 25]) {
        list.push({ id: `timer-${m}`, label: catalog.t("palette.actions.timerFor", { count: m }), keywords: words("timer"), icon: ring, run: then(() => tm.start(m * 60)) });
      }
    }
    if (tm.state === "running") list.push({ id: "timer-pause", label: t("timerPause"), keywords: words("timer"), icon: "M8 5h3v14H8ZM13 5h3v14h-3Z", run: then(tm.pause) });
    if (tm.state === "paused") list.push({ id: "timer-resume", label: t("timerResume"), keywords: words("timer"), icon: "M8 5.5v13l10-6.5Z", run: then(tm.resume) });
    if (tm.state !== "idle") list.push({ id: "timer-stop", label: t("timerStop"), keywords: words("timer"), icon: "M7 7h10v10H7Z", run: after(tm.stop) });
  }
  if (ctx.note) list.push({ id: "note", label: t("note"), keywords: words("note"), icon: "M6 4.5h12v15H6zM9 9h6M9 12.5h6M9 16h3", run: ctx.note });
  if (ctx.noteToIphone) {
    list.push({
      id: "note-iphone",
      label: t("noteIphone"),
      keywords: `${words("note")} ${words("noteIphone")}`,
      icon: "M8.3 3h7.4a1.8 1.8 0 0 1 1.8 1.8v14.4a1.8 1.8 0 0 1-1.8 1.8H8.3a1.8 1.8 0 0 1-1.8-1.8V4.8A1.8 1.8 0 0 1 8.3 3ZM9.5 9h5M9.5 12h5M9.5 15h3",
      run: after(ctx.noteToIphone),
    });
  }
  if (ctx.screen) list.push({ id: "screen", label: t("screen"), keywords: words("screen"), icon: "M4 5.5h16v10H4ZM9 19.5h6M12 15.5v4M10.2 9.2a1.9 1.9 0 1 1 2.6 1.8c-.5.2-.8.6-.8 1.1M12 13.4v.1", run: ctx.screen });
  if (ctx.snip) list.push({ id: "snip", label: t("snip"), keywords: words("snip"), icon: "M6.5 3.5v13a1 1 0 0 0 1 1h13M3.5 6.5h13a1 1 0 0 1 1 1v13", run: ctx.snip });
  if (ctx.record) {
    const rec = ctx.record;
    list.push({
      id: "record",
      label: rec.recording ? t("recordStop") : t("record"),
      keywords: words("record"),
      icon: rec.recording ? "M8 8h8v8H8Z" : "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16Zm0 4.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z",
      run: after(rec.toggle),
    });
  }
  if (ctx.reminder) {
    list.push({ id: "reminder", label: t("reminder"), keywords: words("reminder"), icon: "M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2 2 0 0 0 4 0", run: ctx.reminder });
  }
  list.push({
    id: "settings",
    label: t("settings"),
    keywords: words("settings"),
    icon: "M12 8.6a3.4 3.4 0 1 0 0 6.8 3.4 3.4 0 0 0 0-6.8Z",
    run: after(() => void settingsBridge.open()),
  });
  if (f.integrations) {
    list.push({
      id: "integrations",
      label: t("integrations"),
      keywords: words("integrations"),
      page: "integrations",
      icon: "M9.5 14.5l5-5M8 11l-2 2a3.2 3.2 0 0 0 4.5 4.5l2-2M16 13l2-2a3.2 3.2 0 0 0-4.5-4.5l-2 2",
      run: after(() => void settingsBridge.open("integrations")),
    });
  }
  if (f.remote && ctx.sendPhone) {
    list.push({
      id: "send-phone",
      label: t("sendPhone"),
      keywords: words("sendPhone"),
      icon: "M8.5 3.5h7a1.5 1.5 0 0 1 1.5 1.5v14a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 19V5a1.5 1.5 0 0 1 1.5-1.5ZM10.5 6h3M12 10v6M9.5 12.5 12 10l2.5 2.5",
      run: after(ctx.sendPhone),
    });
  }
  if (f.remote && ctx.findPhone) {
    const glyph = "M8.5 3.5h7a1.5 1.5 0 0 1 1.5 1.5v14a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 19V5a1.5 1.5 0 0 1 1.5-1.5ZM10.5 6h3M4.5 9.5a5 5 0 0 0 0 5M19.5 9.5a5 5 0 0 1 0 5";
    list.push({ id: "find-phone", label: t("findPhone"), keywords: words("findPhone"), icon: glyph, run: after(ctx.findPhone) });
    if (ctx.openFind) list.push({ id: "open-find", label: t("openFind"), keywords: words("findPhone"), icon: glyph, run: after(ctx.openFind) });
  }
  if (f.clipboard) {
    list.push({ id: "clip-clear", label: t("clipClear"), keywords: words("clipboard"), icon: "M6 7h12M9 7V5h6v2M8 7l1 12h6l1-12", run: after(() => void clipboardBridge.clear()) });
  }
  list.push({ id: "quit", label: t("quit"), keywords: words("quit"), icon: "M12 4v8M7.8 6.8a7 7 0 1 0 8.4 0", run: after(ctx.quit) });
  // The iPhone's reminders, last: found by their title, list or "recordatorio";
  // read-only (the iPhone cannot be asked to open Reminders): Enter shows Today.
  const rem = ctx.iphoneReminders;
  if (rem) {
    rem.list.forEach((r, i) => {
      const when = rem.when(r);
      list.push({
        id: `iphone-reminder:${i}`,
        label: when ? catalog.t("palette.actions.iphoneReminderWhen", { title: r.title, when }) : r.title,
        keywords: `${words("iphoneReminder")} ${r.list ?? ""}`,
        icon: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16Z",
        run: rem.show,
      });
    });
  }
  return list;
}
