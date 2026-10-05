import { createEffect, createSignal, onCleanup, type Accessor, type JSX } from "solid-js";
import { settingsBridge } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import "./clock.css";

/** Nothing else to show: the time, quietly. */
export function clockView(catalog: Catalog, open: Accessor<boolean>, ask: () => void): ViewSpec {
  return { id: "clock", size: { width: 360, height: 118 }, render: () => <Clock catalog={catalog} open={open} ask={ask} /> };
}

function Clock(props: { catalog: Catalog; open: Accessor<boolean>; ask: () => void }): JSX.Element {
  const [now, setNow] = createSignal(new Date());
  // Ticks only while the panel is open: a hidden clock costs nothing.
  createEffect(() => {
    if (!props.open()) return;
    setNow(new Date());
    const timer = window.setInterval(() => setNow(new Date()), 10_000);
    onCleanup(() => window.clearInterval(timer));
  });
  const c = props.catalog;
  return (
    <div class="clock">
      <div class="clock-actions">
        <button class="icon-button" aria-label={props.catalog.t("panel.ask")} title={props.catalog.t("panel.ask")} onClick={() => props.ask()}>
          <svg viewBox="0 0 24 24">
            <path d="M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z" />
          </svg>
        </button>
        <button class="icon-button" aria-label={props.catalog.t("panel.settings")} title={props.catalog.t("panel.settings")} onClick={() => void settingsBridge.open()}>
          <svg viewBox="0 0 24 24">
            <path d="M12 8.6a3.4 3.4 0 1 0 0 6.8 3.4 3.4 0 0 0 0-6.8Zm-1-5.1h2l.45 2.4 1.75.75 2-1.4 1.45 1.45-1.4 2 .75 1.75 2.4.45v2l-2.4.45-.75 1.75 1.4 2-1.45 1.45-2-1.4-1.75.75-.45 2.4h-2l-.45-2.4-1.75-.75-2 1.4-1.45-1.45 1.4-2-.75-1.75-2.4-.45v-2l2.4-.45.75-1.75-1.4-2L6.75 4.7l2 1.4 1.75-.75Z" />
          </svg>
        </button>
      </div>
      <span class="clock-time">{c.time(now())}</span>
      <span class="clock-day">
        <span class="clock-weekday">{c.date(now(), { weekday: "long" })}</span>
        <span class="clock-date">{c.date(now(), { day: "numeric", month: "long" })}</span>
      </span>
    </div>
  );
}
