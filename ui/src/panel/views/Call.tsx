// A call ringing (WhatsApp, Phone Link, Teams, Discord…): the island opens big
// on it, as a phone's does — who, from which app, and a button that opens the
// app. ASTRA cannot answer a call itself (Windows does not let another app
// press a notification's buttons): Windows' own banner, with its Answer
// button, always stays (crates/astra-app/src/notifications.rs). A call to the
// iPhone through Phone Link (Settings › iPhone) shows the iPhone's app with an
// «iPhone» badge, and its button opens Phone Link. With «Fotos de los
// contactos» on (Settings › iPhone › iCloud) a caller in the iCloud contacts
// shows their photo and the name they have there (by number or by name, any
// app); else their initial, as before.

import { createSignal, Show, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { NotificationsStore } from "../../state/notifications";
import type { ViewSpec } from "../Panel";
import { Icon, IphoneBadge, Photo } from "./Notifications";
import { initialOf, tileColour } from "./notificationGroups";
import "./call.css";

const PHONE = "M6.6 10.8a15.1 15.1 0 0 0 6.6 6.6l2.2-2.2a1 1 0 0 1 1-.25c1.1.37 2.3.57 3.6.57a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1A17 17 0 0 1 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.45.57 3.57a1 1 0 0 1-.25 1Z";
const CAMERA = "M4 6.5h10a2 2 0 0 1 2 2v1.6l3.4-2.3a1 1 0 0 1 1.6.8v6.8a1 1 0 0 1-1.6.8L16 13.9v1.6a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2Z";

export function incomingView(catalog: Catalog, store: NotificationsStore, close: () => void): ViewSpec {
  return {
    id: "incoming",
    size: { width: 440, height: 116 },
    // It rings until it stops (then the drop closes itself): no closing on a timer.
    pinned: true,
    render: () => <Incoming catalog={catalog} store={store} close={close} />,
  };
}

function Incoming(props: { catalog: Catalog; store: NotificationsStore; close: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`call.${k}`, a);
  const [failed, setFailed] = createSignal(false);
  return (
    <Show when={props.store.rung()}>
      {(c) => {
        const app = () => c().app || props.catalog.t("notifications.unknownApp");
        const face = () => props.store.face(c().id);
        /** The contact's name, else who the notification says. */
        const who = () => face()?.name || c().who;
        /** The app «Abrir» opens: an iPhone call's, Phone Link. */
        const opener = () => props.store.via(c().appId)?.app || app();
        const can = () => props.store.openable(c().appId);
        const open = async () => {
          if (!can()) return;
          if (await props.store.open(c().id)) props.close();
          else setFailed(true);
        };
        return (
          <div class="call" role="alertdialog" aria-label={t(c().video ? "videoFrom" : "voiceFrom", { who: who(), app: app() })}>
            <div class="call-face" aria-hidden="true">
              <span class="call-wave" />
              <span class="call-wave call-wave-2" />
              <span class="call-avatar" style={{ "--tile": tileColour(who()) }}>
                {initialOf(who())}
                <Photo src={face()?.photo ?? null} class="call-photo" />
              </span>
              <span class="call-badge">
                <Icon store={props.store} appId={c().appId} app={app()} size="small" />
              </span>
            </div>
            <div class="call-text">
              <span class="call-kind">
                {t(c().video ? "video" : "voice", { app: app() })}
                <Show when={props.store.iphone(c().appId)}>
                  <IphoneBadge catalog={props.catalog} via={props.store.via(c().appId)?.app} />
                </Show>
              </span>
              <strong class="call-who">{who()}</strong>
              <Show when={face() && face()!.name !== c().who}>
                <span class="call-number">{c().who}</span>
              </Show>
              <Show when={failed() || !can()}>
                <span class="call-note">{failed() ? props.catalog.t("notifications.cantOpen", { app: opener() }) : t("answerThere")}</span>
              </Show>
            </div>
            <Show when={can()}>
              <button class="call-open" onClick={() => void open()} aria-label={t("open", { app: opener() })} title={t("open", { app: opener() })}>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d={c().video ? CAMERA : PHONE} />
                </svg>
                <span>{t("openShort")}</span>
              </button>
            </Show>
          </div>
        );
      }}
    </Show>
  );
}
