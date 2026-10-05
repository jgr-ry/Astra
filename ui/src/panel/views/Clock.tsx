import { createSignal, onCleanup, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import "./clock.css";

/** Nothing else to show: the time, quietly. */
export function clockView(catalog: Catalog): ViewSpec {
  return { id: "clock", size: { width: 360, height: 118 }, render: () => <Clock catalog={catalog} /> };
}

function Clock(props: { catalog: Catalog }): JSX.Element {
  const [now, setNow] = createSignal(new Date());
  const timer = window.setInterval(() => setNow(new Date()), 10_000);
  onCleanup(() => window.clearInterval(timer));
  const time = new Intl.DateTimeFormat(props.catalog.tag, { hour: "2-digit", minute: "2-digit" });
  const day = new Intl.DateTimeFormat(props.catalog.tag, { weekday: "long" });
  const date = new Intl.DateTimeFormat(props.catalog.tag, { day: "numeric", month: "long" });
  return (
    <div class="clock">
      <span class="clock-time">{time.format(now())}</span>
      <span class="clock-day">
        <span class="clock-weekday">{day.format(now())}</span>
        <span class="clock-date">{date.format(now())}</span>
      </span>
    </div>
  );
}
