// Something an iPhone Shortcut sent (crates/astra-app/src/shortcuts.rs): a
// note with Copy, a link with Open (opened only on that click, http/https
// only), or text that is already on the PC's clipboard. Shown once. The same
// card for «Abrir en el PC» (crates/astra-app/src/iphone.rs, `handoff`): a
// link with Abrir (its domain large) or text with Copiar, cut if long.

import { createSignal, Match, Show, Switch, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import { hostOf, type ShortcutStore } from "../../state/shortcut";
import type { ViewSpec } from "../Panel";
import "./shortcut.css";

export function shortcutView(catalog: Catalog, store: ShortcutStore, close: () => void): ViewSpec {
  return {
    id: "shortcut",
    size: { width: 420, height: 132 },
    render: () => <Shortcut catalog={catalog} store={store} close={close} />,
  };
}

const PHONE = "M8.5 2.8h7a1.8 1.8 0 0 1 1.8 1.8v14.8a1.8 1.8 0 0 1-1.8 1.8h-7a1.8 1.8 0 0 1-1.8-1.8V4.6a1.8 1.8 0 0 1 1.8-1.8ZM10.5 4.6h3";
const LINK = "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1";
const CHECK = "M6.5 12.5l3.6 3.6 7.4-8";

function Shortcut(props: { catalog: Catalog; store: ShortcutStore; close: () => void }): JSX.Element {
  const t = (k: string) => props.catalog.t(`shortcut.${k}`);
  const [note, setNote] = createSignal<string | null>(null);
  return (
    <Show when={props.store.pushed()}>
      {(p) => {
        const copy = async () => setNote((await props.store.copy()) ? t("copied") : t("copyFailed"));
        const open = async () => {
          if (await props.store.open()) {
            props.store.clear();
            props.close();
          } else setNote(t("openFailed"));
        };
        return (
          <div class="sc" data-kind={p().kind}>
            <span class="sc-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24">
                <path d={p().kind === "link" ? LINK : p().kind === "clipboard" ? CHECK : PHONE} />
              </svg>
            </span>
            <div class="sc-body">
              <span class="sc-title">
                {note() ?? t(p().handoff ? (p().kind === "link" ? "titleHandoff" : "titleHandoffText") : p().kind === "link" ? "titleLink" : p().kind === "clipboard" ? "titleClipboard" : "titleText")}
                <Show when={p().cut && !note()}>
                  <span class="sc-cut"> · {t("cut")}</span>
                </Show>
              </span>
              <Switch>
                <Match when={p().kind === "link"}>
                  <span class="sc-host">{hostOf(p().value)}</span>
                  <span class="sc-url">{p().value}</span>
                </Match>
                <Match when={true}>
                  <span class="sc-text">{p().value}</span>
                </Match>
              </Switch>
            </div>
            <div class="sc-actions">
              <Switch>
                <Match when={p().kind === "link"}>
                  <button class="pill primary" onClick={() => void open()}>
                    {t("open")}
                  </button>
                  <button class="pill" onClick={() => void copy()}>
                    {t("copy")}
                  </button>
                </Match>
                <Match when={p().kind === "text"}>
                  <button class="pill primary" onClick={() => void copy()}>
                    {t("copy")}
                  </button>
                </Match>
              </Switch>
              <button
                class="pill"
                onClick={() => {
                  props.store.clear();
                  props.close();
                }}
              >
                {t("close")}
              </button>
            </div>
          </div>
        );
      }}
    </Show>
  );
}
