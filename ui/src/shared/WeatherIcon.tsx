// The weather as a small line drawing, from a WMO code: the Today page and
// the closed notch share it (the colours come from the panel's CSS).

import { Show, type JSX } from "solid-js";
import "./weatherIcon.css";

/** The look of a WMO code (crates/astra-core/src/weather.rs `kind`). */
export function weatherKind(code: number): string {
  if (code === 0) return "clear";
  if (code === 1 || code === 2) return "partly";
  if (code === 3) return "cloudy";
  if (code === 45 || code === 48) return "fog";
  if (code >= 51 && code <= 57) return "drizzle";
  if (code >= 61 && code <= 67) return "rain";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "snow";
  if (code >= 80 && code <= 82) return "showers";
  if (code >= 95 && code <= 99) return "storm";
  return "cloudy";
}

const SUN = "M12 7.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9ZM12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M4.9 19.1l1.8-1.8M17.3 6.7l1.8-1.8";
const MOON = "M19 14.5A7.5 7.5 0 0 1 9.5 5a7.5 7.5 0 1 0 9.5 9.5Z";
const CLOUD = "M7.5 18.5h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.6 1.4A3.3 3.3 0 0 0 7.5 18.5Z";
const RAIN = "M9 20.5l-1 2M13 20.5l-1 2M17 20.5l-1 2";
const SNOW = "M9 21h.01M13 22h.01M17 21h.01";
const BOLT = "M13 17l-2 3.5h3L12 24";
const FOG = "M4 20h16M6 23h12";

/** A small drawing of the weather (lines only, the panel's colours). */
export function WeatherIcon(props: { code: number; day: boolean }): JSX.Element {
  const k = () => weatherKind(props.code);
  return (
    <svg class="wx-icon" viewBox="0 0 24 24" aria-hidden="true" data-kind={k()}>
      <Show when={k() === "clear"}>
        <path class="wx-sun" d={props.day ? SUN : MOON} />
      </Show>
      <Show when={k() !== "clear"}>
        <Show when={k() === "partly"}>
          <path class="wx-sun wx-behind" d={props.day ? SUN : MOON} transform="translate(-4 -4) scale(0.7)" />
        </Show>
        <path class="wx-cloud" d={CLOUD} transform={k() === "partly" ? "translate(2 0)" : "translate(0 -3)"} />
        <Show when={k() === "rain" || k() === "showers" || k() === "drizzle"}>
          <path class="wx-drops" d={RAIN} transform="translate(0 -5)" />
        </Show>
        <Show when={k() === "snow"}>
          <path class="wx-drops" d={SNOW} transform="translate(0 -5)" />
        </Show>
        <Show when={k() === "storm"}>
          <path class="wx-bolt" d={BOLT} transform="translate(0 -6)" />
        </Show>
        <Show when={k() === "fog"}>
          <path class="wx-drops" d={FOG} transform="translate(0 -4)" />
        </Show>
      </Show>
    </svg>
  );
}
