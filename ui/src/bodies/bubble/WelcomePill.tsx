// «Hola de nuevo» (crates/astra-app welcome.rs, a quick alert): right after
// unlocking, the island greets the user — a hand that waves, «Hola de
// nuevo, Jose», how long the PC was locked, and a chip for each kind of
// thing that arrived meanwhile (missed calls, agents waiting, notifications,
// downloads, agents done; three at most, the most pressing first). Nothing
// new: «Hola de nuevo · todo tranquilo». It slides in on the island's spring
// out of a blur, the chips pop in one after another, and a moment before its
// time is up it leaves the way it came (state/hud.ts HUD_LEAVE_MS); a click
// opens «Mientras no estabas» (main.tsx). Reduced motion: a short fade.

import { createEffect, createSignal, For, onCleanup, Show, type JSX } from "solid-js";
import type { WelcomeSummary } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { HUD_LEAVE_MS, type Hud } from "../../state/hud";

type Welcome = Extract<Hud, { kind: "welcome" }>;

/** The chips' glyphs (24×24, stroked). */
const CHIP = {
  missed: "M7.4 4.6 9.6 4l1.6 3.8-1.7 1.3a9.4 9.4 0 0 0 5.4 5.4l1.3-1.7 3.8 1.6-.6 2.2a2 2 0 0 1-2.1 1.5A13.6 13.6 0 0 1 5.9 6.7a2 2 0 0 1 1.5-2.1ZM15 4.5l4.5 4.5M19.5 4.5 15 9",
  agent: "M5 7l4 5-4 5M11 17h8",
  bell: "M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2 2 0 0 0 4 0",
  download: "M12 4v11M7 10l5 5 5-5M5 20h14",
  done: "M5 12.5l4.2 4.2L19 7",
};

export interface Chip {
  id: keyof typeof CHIP;
  count: number;
}

/** The chips, the most pressing first, three at most. */
export function chipsOf(s: WelcomeSummary): Chip[] {
  const all: Chip[] = [
    { id: "missed", count: s.missedCalls },
    { id: "agent", count: s.agentsWaiting },
    { id: "bell", count: s.notifications },
    { id: "download", count: s.downloads },
    { id: "done", count: s.agentsFinished },
  ];
  return all.filter((c) => c.count > 0).slice(0, 3);
}

/** "42 min", "1 h 5 min", "3 h". */
export function awayText(c: Catalog, ms: number): string {
  const minutes = Math.max(1, Math.round(ms / 60_000));
  if (minutes < 60) return c.t("back.minutes", { count: minutes });
  const h = Math.floor(minutes / 60);
  return minutes % 60 === 0 ? c.t("back.hoursOnly", { h }) : c.t("back.hours", { h, m: minutes % 60 });
}

/** What the greeting says, read out whole (its title and the screen reader's label). */
export function welcomeLabel(c: Catalog, w: Welcome): string {
  const t = (k: string, a?: Record<string, string | number>) => c.t(`bubble.welcome.${k}`, a);
  const hello = w.name ? t("helloName", { name: w.name }) : t("hello");
  if (w.quiet) return `${hello} · ${t("quiet")}`;
  const parts = chipsOf(w.summary).map((ch) => t(`chip.${ch.id}`, { count: ch.count }));
  return [`${hello} · ${t("away", { long: awayText(c, w.until - w.since) })}`, ...parts].join(" · ");
}

/** A hand, open: four fingers, the thumb and the palm. */
function Hand(): JSX.Element {
  return (
    <svg class="qk-hi-hand" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M8.2 12.6V6.2a1.3 1.3 0 0 1 2.6 0v5.2M10.8 11V4.8a1.3 1.3 0 0 1 2.6 0V11M13.4 11.2V5.8a1.3 1.3 0 0 1 2.6 0v6.4M16 12.2V8.6a1.3 1.3 0 0 1 2.6 0v5.6a6.6 6.6 0 0 1-6.6 6.6h-.6a6 6 0 0 1-4.9-2.6l-2.6-3.9a1.3 1.3 0 0 1 2.1-1.5l1.8 2.2" />
    </svg>
  );
}

export function WelcomePill(props: { hud: Welcome; until?: number; catalog: Catalog }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`bubble.welcome.${k}`, a);
  // A moment before its time is up it leaves (as the AirPods pill).
  const [leaving, setLeaving] = createSignal(false);
  createEffect(() => {
    const until = props.until ?? Number.POSITIVE_INFINITY;
    setLeaving(false);
    if (!Number.isFinite(until)) return;
    const timer = window.setTimeout(() => setLeaving(true), Math.max(0, until - Date.now() - HUD_LEAVE_MS));
    onCleanup(() => window.clearTimeout(timer));
  });
  const hello = () => (props.hud.name ? t("helloName", { name: props.hud.name }) : t("hello"));
  return (
    <span class="qk-hi" data-quiet={props.hud.quiet ? "" : undefined} data-leaving={leaving() ? "" : undefined} title={welcomeLabel(props.catalog, props.hud)}>
      <span class="qk-slot qk-hi-art">
        <Hand />
      </span>
      <span class="qk-label qk-hi-text">
        <span class="qk-hi-name">{hello()}</span>
        <span class="qk-soft qk-hi-state">{props.hud.quiet ? `· ${t("quiet")}` : awayText(props.catalog, props.hud.until - props.hud.since)}</span>
      </span>
      <Show when={!props.hud.quiet}>
        <span class="qk-hi-chips">
          <For each={chipsOf(props.hud.summary)}>
            {(ch, i) => (
              <span class="qk-hi-chip" data-id={ch.id} style={{ "--k": i() }} aria-label={t(`chip.${ch.id}`, { count: ch.count })}>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d={CHIP[ch.id]} />
                </svg>
                <b>{ch.count > 99 ? "99+" : ch.count}</b>
              </span>
            )}
          </For>
        </span>
      </Show>
    </span>
  );
}
