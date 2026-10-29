// Dev only (not shipped): the closed notch's glyphs, big, in both tones.
import { render } from "solid-js/web";
import { ActivityGlyphs, type Activity } from "../src/bodies/bubble/Activity";
import "../src/bodies/bubble/bubble.css";

const acts: Activity[] = [
  { kind: "weather", code: 61, day: true, temp: "14°" },
  { kind: "weather", code: 0, day: false, temp: "9°" },
  { kind: "weather", code: 2, day: true, temp: "21°" },
  { kind: "battery", percent: 64, text: "64 %", charging: false, low: false },
  { kind: "battery", percent: 12, text: "12 %", charging: false, low: true },
  { kind: "battery", percent: 45, text: "45 %", charging: true, low: false },
  { kind: "clock", time: "17:42" },
  { kind: "agent", state: "done" },
];
render(
  () =>
    acts.map((a, i) => (
      <div class="stage notch" data-tone={i % 2 ? "light" : "dark"} style="position:static">
        <ActivityGlyphs activity={a} />
      </div>
    )),
  document.getElementById("root")!,
);
