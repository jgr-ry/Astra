// Which view the open panel shows. Pure, so the rules are tested, not eyeballed.
//
// Order is priority: the first available view is what opening the drop shows,
// unless the user picked another one with the page dots while it was open. A
// permission request takes the panel to itself until it is answered.

export type ViewId =
  | "approval"
  | "question"
  | "notice"
  | "notifications"
  | "arrived"
  | "agent"
  | "media"
  | "integrations"
  /** The smart home's tiles (Home Assistant). */
  | "smartHome"
  /** A sensor that alerted: a door opened, the doorbell (with the camera). */
  | "homeAlert"
  | "clock"
  | "timer"
  | "note"
  | "sound"
  | "files"
  | "fileArrived"
  /** A new capture's thumbnail with its actions (or a recording just saved). */
  | "shot"
  | "phone"
  | "whatsNew"
  /** Back after a while away (and good morning): what arrived meanwhile. */
  | "back"
  | "system"
  | "chat"
  | "palette"
  /** The call going on (its app, how long, Silenciar / Colgar / Abrir), and
   *  which apps use the camera and the microphone (a click on the dot). */
  | "inUse"
  /** A call ringing: who, from which app, and a button to open it. */
  | "incoming"
  /** Steam: a game ready to play (Jugar), or how long one was played. */
  | "game"
  /** AirPods: the case opened (or they connected): each bud's and the case's battery. */
  | "airpods"
  /** Something an iPhone Shortcut sent: a note (Copy) or a link (Open). */
  | "shortcut"
  /** Files dragged onto the island with the phone on: send to the phone, or ask the AI. */
  | "dropTarget"
  /** Printing: the document and its pages, "Impreso", or what is wrong — and "Ver cola". */
  | "printer"
  /** «Oye ASTRA»: listening, thinking, what was done, or the AI's answer. */
  | "voice"
  /** «Programación»: the local servers up (Abrir, Copiar, Parar) and the
   *  builds going on or just ended, with `astra run`'s errors. */
  | "dev"
  /** «En curso»: the one thing going on that was tapped in the island
   *  (Steam downloading, a download, a live item, a parcel, the recording,
   *  a device low on battery), big, live, with what can be done. */
  | "now";

export interface Availability {
  /** A coding agent is waiting for a yes or a no. */
  approval: boolean;
  /** Claude is waiting for answers to its questions. */
  question?: boolean;
  /** A coding agent session is running or just finished. */
  agent: boolean;
  /** Something is playing (or paused) in a media session. */
  media: boolean;
  /** At least one integration is connected. */
  integrations?: boolean;
  /** The smart home is on, set up, with tiles chosen. */
  smartHome?: boolean;
  /** An automation left a note. */
  notice?: boolean;
  /** Windows notifications are waiting (the Notifications feature). */
  notifications?: boolean;
  /** Each app's volume can be read here (the Sound page). */
  sound?: boolean;
  /** Screenshots, downloads or the phone are on (the Files page). */
  files?: boolean;
  /** The phone has something to show: an offer, a message, a transfer. */
  phone?: boolean;
  /** An update's news, not seen yet. */
  whatsNew?: boolean;
  /** Back after a while away: what arrived meanwhile (or good morning). */
  back?: boolean;
  /** Features switched off leave the drop (both on unless said otherwise). */
  system?: boolean;
  chat?: boolean;
  /** A call is going on (an app holding the microphone or the camera): its
   *  page comes first, like the phone's. */
  call?: boolean;
  /** Some app uses the camera or the microphone (the dot): its page is there,
   *  last, while it does. */
  inUse?: boolean;
  /** A local server is up or a build goes on (or just ended): «Programación». */
  dev?: boolean;
  /** Something going on was tapped in the island: «En curso», first. */
  now?: boolean;
}

/** The panel's pages the user can show, hide and order (Settings › Drop). */
export type PageId =
  | "notifications"
  | "agent"
  | "media"
  | "integrations"
  | "smartHome"
  | "clock"
  | "timer"
  | "note"
  | "sound"
  | "files"
  | "system"
  | "chat";
export interface PageSetting {
  id: PageId;
  visible: boolean;
}

/** The default order (the same as Rust's `PanelPage::ALL`). */
export const DEFAULT_PAGES: PageSetting[] = (
  [
    "notifications",
    "agent",
    "media",
    "integrations",
    "smartHome",
    "clock",
    "timer",
    "note",
    "sound",
    "files",
    "system",
    "chat",
  ] as PageId[]
).map((id) => ({ id, visible: true }));

/**
 * The views the panel can show now, in order. A permission request (then a
 * question) takes the panel to itself; a note from an automation comes first;
 * then the user's pages in the user's order, the hidden ones left out — except
 * the one asked for by name (`asked`: the quick note's shortcut, "Reminder" in
 * the palette, a timer that rings), which is there, in its place, while it is
 * the one asked for. With nothing to show, the clock (so the panel is never
 * empty).
 */
export function availableViews(
  a: Availability,
  pages: PageSetting[] = DEFAULT_PAGES,
  asked: ViewId | null = null,
): ViewId[] {
  if (a.approval) return ["approval"];
  if (a.question) return ["question"];
  const has: Record<PageId, boolean> = {
    notifications: !!a.notifications,
    agent: a.agent,
    media: a.media,
    integrations: !!a.integrations,
    smartHome: !!a.smartHome,
    clock: true,
    timer: true,
    note: true,
    sound: !!a.sound,
    files: !!a.files,
    system: a.system !== false,
    chat: a.chat !== false,
  };
  const views: ViewId[] = [];
  // The phone waits for an answer (or shows a transfer): first.
  if (a.phone) views.push("phone");
  // A call going on: its page (hang up, mute), before the rest — a page among
  // the others, never the only one (QA: stuck on it during a Discord call).
  if (a.call) views.push("inUse");
  if (a.whatsNew) views.push("whatsNew");
  if (a.back) views.push("back");
  if (a.notice) views.push("notice");
  // «En curso» while the tapped thing's card is open.
  if (a.now) views.push("now");
  // «Programación» while there is something on it: before the user's pages.
  if (a.dev) views.push("dev");
  for (const p of pages) {
    if ((p.visible || p.id === asked) && has[p.id] && !views.includes(p.id))
      views.push(p.id);
  }
  // The camera and the microphone in use, no call: the dot's page, last.
  if ((a.inUse || a.call) && !views.includes("inUse")) views.push("inUse");
  if (views.length === 0) views.push("clock");
  return views;
}

/**
 * The user's pick while it is still available; otherwise the first. The
 * command palette is not a page: it shows whenever asked for, except over a
 * permission request. The call and the camera and microphone (`inUse`) are a
 * page while something uses them: the dots page away from them like from any
 * other. Nor is a notification that just arrived
 * (`arrived`, shown alone while it is still there; then the list), nor a
 * call ringing (`incoming`, while it rings).
 */
/** What is going on that can claim the panel (each false when left out). */
export interface ViewFlags {
  arrived?: boolean;
  fileArrived?: boolean;
  ringing?: boolean;
  game?: boolean;
  shot?: boolean;
  airpods?: boolean;
  shortcut?: boolean;
  printing?: boolean;
  homeAlert?: boolean;
  voice?: boolean;
}

export function chooseView(
  available: ViewId[],
  chosen: ViewId | null,
  flags: ViewFlags = {},
): ViewId {
  // A call ringing comes first, even before an agent waiting: it cannot wait.
  if (chosen === "incoming" && flags.ringing) return "incoming";
  if (chosen === "game" && flags.game) return "game";
  // A card told once (AirPods, a Shortcut's note): while it is there.
  if (chosen === "airpods" && flags.airpods) return "airpods";
  if (chosen === "shortcut" && flags.shortcut) return "shortcut";
  // Printing (a problem opens it by itself): while there is something to say.
  if (chosen === "printer" && flags.printing) return "printer";
  if (chosen === "homeAlert" && flags.homeAlert) return "homeAlert";
  // Files being dragged in: where they can go (not over a permission request).
  if (
    chosen === "dropTarget" &&
    available[0] !== "approval" &&
    available[0] !== "question"
  )
    return "dropTarget";
  if (available[0] === "approval" || available[0] === "question")
    return available[0];
  // Spoken to: the voice, while it is going on (never over a permission request).
  if (chosen === "voice" && flags.voice) return "voice";
  if (chosen === "palette") return chosen;
  if (chosen === "arrived")
    return flags.arrived
      ? "arrived"
      : available.includes("notifications")
        ? "notifications"
        : available[0];
  // The file that just arrived, while there is one to show; the list after
  // (never an empty "arrived" page).
  if (chosen === "fileArrived")
    return !available.includes("files")
      ? available[0]
      : flags.fileArrived
        ? "fileArrived"
        : "files";
  // A new capture (or a recording being saved), while there is one: alone,
  // like a file that just arrived.
  if (chosen === "shot") return flags.shot ? "shot" : available[0];
  return chosen !== null && available.includes(chosen) ? chosen : available[0];
}

/**
 * What a click on the closed drop opens: the music while it plays (Settings ›
 * Drop › "A click opens"), else whatever was already picked (`null`: the first
 * page). On the notch or the island, a note waiting in it (a reminder, an
 * automation's note, unread notifications) is what the user is looking at:
 * the click opens that, music or not.
 */
export function tapChoice(
  chosen: ViewId | null,
  playing: boolean,
  tapOpens: "media" | "first",
  waiting: "notice" | "notifications" | null = null,
): ViewId | null {
  if (waiting) return waiting;
  return tapOpens === "media" && playing ? "media" : chosen;
}

/** The page that goes with what the island's side bubble shows (a click on it opens that). */
export function viewOfActivity(
  kind:
    | "media"
    | "agent"
    | "notice"
    | "clock"
    | "timer"
    | "event"
    | "weather"
    | "battery"
    | "call"
    | "meeting"
    | "stopwatch"
    | "download"
    | "phone"
    | "device"
    | "recording"
    | "live"
    | "parcel"
    | "steam",
): ViewId {
  switch (kind) {
    case "steam":
      return "now";
    case "parcel":
      return "notifications";
    case "recording":
      return "shot";
    case "live":
      return "integrations";
    case "download":
      return "files";
    case "phone":
      return "phone";
    case "device":
      return "system";
    case "call":
      return "inUse";
    case "stopwatch":
      return "timer";
    case "meeting":
      return "clock";
    case "media":
      return "media";
    case "agent":
      return "agent";
    case "notice":
      return "notice";
    case "timer":
      return "timer";
    case "battery":
      return "system";
    case "clock":
    case "event":
    case "weather":
      return "clock";
  }
}

/** Views shown alone, over the pages (no dots under them): the palette, an
 *  alert or a card told once, the call ringing. The call going on and the
 *  camera and microphone (`inUse`) are not among them: they are pages. */
const ALONE: ReadonlySet<ViewId> = new Set<ViewId>([
  "palette",
  "arrived",
  "fileArrived",
  "shot",
  "incoming",
  "game",
  "airpods",
  "shortcut",
  "dropTarget",
  "printer",
  "homeAlert",
  "voice",
]);

/** How many page dots go under `current`: none under a view shown alone,
 *  else one per available view. */
export function dotsUnder(current: ViewId, available: ViewId[]): number {
  return ALONE.has(current) ? 0 : available.length;
}

/** The view `step` pages away from `current`, clamped to the ends. */
export function stepView(
  available: ViewId[],
  current: ViewId,
  step: number,
): ViewId {
  const i = Math.max(0, available.indexOf(current));
  return available[Math.min(available.length - 1, Math.max(0, i + step))];
}

/** Which way the pages moved: the new one lies after (`next`) or before (`prev`) the old. */
export type PageDirection = "next" | "prev";

/** The way from one view to another among the pages, or null when either is
 *  not a page (an alert, the palette). */
export function pageDirection(
  ids: readonly string[] | undefined,
  from: string | undefined,
  to: string,
): PageDirection | null {
  if (!ids || from === undefined) return null;
  const i = ids.indexOf(from);
  const j = ids.indexOf(to);
  if (i < 0 || j < 0 || i === j) return null;
  return j > i ? "next" : "prev";
}
