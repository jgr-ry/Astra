// "What's new" after an update (ADR 0015): what this version brings, once,
// in the drop. The list is in the catalogues (`whatsNew.v0_3_0_beta_1.1`, `.2`…:
// the version with every character but letters and digits as "_").

import { For, type Accessor, type JSX } from "solid-js";
import { settingsBridge } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import "./whatsnew.css";

/** The catalogue key of a version's news (as `astra_core::whatsnew::news_key`). */
export function newsKey(version: string): string {
  return `whatsNew.v${version.replace(/[^0-9A-Za-z]/g, "_")}`;
}

/** The news of `version`, in order (as many as the catalogue has). */
export function newsOf(catalog: Catalog, version: string): string[] {
  const base = newsKey(version);
  const out: string[] = [];
  for (let i = 1; i <= 20 && catalog.has(`${base}.${i}`); i++) out.push(catalog.t(`${base}.${i}`));
  return out;
}

export function whatsNewView(catalog: Catalog, version: Accessor<string | null>, done: () => void): ViewSpec {
  return {
    id: "whatsNew",
    get size() {
      // Each line wraps at about 66 characters at this width.
      const lines = newsOf(catalog, version() ?? "").reduce((sum, l) => sum + Math.ceil(l.length / 66), 0);
      const items = newsOf(catalog, version() ?? "").length;
      return { width: 520, height: 100 + Math.max(1, lines) * 18 + items * 3 };
    },
    // Read at leisure (no timer closes it), but not in the way: a click
    // elsewhere closes it like any page, and counts as seen (main.tsx).
    stay: true,
    render: () => <WhatsNew catalog={catalog} version={version} done={done} />,
  };
}

function WhatsNew(props: { catalog: Catalog; version: Accessor<string | null>; done: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`whatsNew.${k}`, a);
  return (
    <div class="wn">
      <div class="wn-head">
        <span class="wn-badge">{props.version()}</span>
        <span class="wn-title">{t("title")}</span>
      </div>
      <ul class="wn-list">
        <For each={newsOf(props.catalog, props.version() ?? "")}>{(line, i) => <li style={{ "--i": i() }}>{line}</li>}</For>
      </ul>
      <div class="wn-actions">
        <span class="wn-grow" />
        <button
          class="wn-btn"
          onClick={() => {
            void settingsBridge.open("features");
            props.done();
          }}
        >
          {t("features")}
        </button>
        <button class="wn-btn wn-primary" onClick={() => props.done()}>
          {t("ok")}
        </button>
      </div>
    </div>
  );
}
