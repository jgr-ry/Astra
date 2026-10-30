// What the green or yellow dot of the notch and the island means: which apps
// are using the camera and the microphone now (a click on the dot opens it).

import { For, Show, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { InUseStore } from "../../state/inUse";
import type { ViewSpec } from "../Panel";
import "./inuse.css";

export function inUseView(catalog: Catalog, store: InUseStore): ViewSpec {
  return {
    id: "inUse",
    get size() {
      const rows = (store.now().camera.length > 0 ? 1 : 0) + (store.now().microphone.length > 0 ? 1 : 0);
      return { width: 360, height: 56 + Math.max(1, rows) * 44 };
    },
    render: () => <InUsePanel catalog={catalog} store={store} />,
  };
}

function InUsePanel(props: { catalog: Catalog; store: InUseStore }): JSX.Element {
  const t = (k: string) => props.catalog.t(`inUse.${k}`);
  const names = (list: { name: string }[]) => props.catalog.list(list.map((u) => u.name));
  const now = () => props.store.now();
  return (
    <div class="iu">
      <b class="iu-title">{t("title")}</b>
      <Show when={now().camera.length + now().microphone.length > 0} fallback={<p class="iu-none">{t("nobody")}</p>}>
        <For each={(["camera", "microphone"] as const).filter((k) => now()[k].length > 0)}>
          {(k) => (
            <div class="iu-row" data-kind={k}>
              <span class="iu-dot" aria-hidden="true" />
              <span class="iu-what">{t(k)}</span>
              <span class="iu-apps">{names(now()[k])}</span>
            </div>
          )}
        </For>
      </Show>
    </div>
  );
}
