// A note from one of the user's automations ("Battery at 20 %"), a reminder of
// theirs or of an event. It waits in the drop until it is dismissed; several
// stack, newest first. Each kind has its own icon and colour (the id says
// which: `reminder-…`, `event-…`).

import { Show, type Accessor, type JSX } from "solid-js";
import { FIND_MY_URL, integrationsBridge, settingsBridge, type MeetingService } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import { join, SERVICE_NAMES } from "../../shared/meetings";
import "./notice.css";

export interface Notice {
  id: string;
  /** The rule's name. */
  title: string;
  text: string;
  /** A Settings page that goes with it ("updates"): a button opens it. */
  settings?: string;
  /** An event about to begin that is a video call: a button joins it. */
  join?: { uid: string; start: number; service: MeetingService };
  /** «Buscar mi iPhone» just went: a button opens icloud.com/find, which
   *  rings the iPhone even on silent (a notification does not). */
  find?: boolean;
}

export function noticeView(catalog: Catalog, notices: Accessor<Notice[]>, dismiss: () => void): ViewSpec {
  return {
    id: "notice",
    size: { width: 380, height: 104 },
    render: () => <NoticePanel catalog={catalog} notices={notices} dismiss={dismiss} />,
  };
}

/** A bolt for an automation's note, a bell for a reminder, a calendar for an event. */
const ICONS = {
  note: "M13 3 5 13.5h6L10 21l8-10.5h-6Z",
  reminder: "M12 3.2a1.3 1.3 0 0 1 1.3 1.3v.6a6 6 0 0 1 4.7 5.9v4.2l1.6 2.1a.8.8 0 0 1-.6 1.3H5a.8.8 0 0 1-.6-1.3L6 15.2V11a6 6 0 0 1 4.7-5.9v-.6A1.3 1.3 0 0 1 12 3.2ZM9.8 19.8h4.4a2.2 2.2 0 0 1-4.4 0Z",
  find: "M8.5 2.5h7A1.5 1.5 0 0 1 17 4v16a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 20V4a1.5 1.5 0 0 1 1.5-1.5Zm.5 2v15h6v-15Zm2 13h2v1h-2Z",
  event: "M7.5 3.5a1 1 0 0 1 1 1V5h7v-.5a1 1 0 1 1 2 0V5h.5A2.5 2.5 0 0 1 20.5 7.5v10A2.5 2.5 0 0 1 18 20H6a2.5 2.5 0 0 1-2.5-2.5v-10A2.5 2.5 0 0 1 6 5h.5v-.5a1 1 0 0 1 1-1ZM5.5 10v7.5c0 .3.2.5.5.5h12c.3 0 .5-.2.5-.5V10Z",
};
export function noticeKind(id: string): keyof typeof ICONS {
  return id.startsWith("reminder-") ? "reminder" : id.startsWith("event-") ? "event" : id.startsWith("find-") ? "find" : "note";
}

function NoticePanel(props: { catalog: Catalog; notices: Accessor<Notice[]>; dismiss: () => void }): JSX.Element {
  const first = () => props.notices()[0];
  const more = () => props.notices().length - 1;
  return (
    <Show when={first()}>
      {(n) => (
        <div class="notice">
          <span class="notice-icon" data-kind={noticeKind(n().id)} aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <path d={ICONS[noticeKind(n().id)]} />
            </svg>
          </span>
          <div class="notice-body">
            <span class="notice-title">
              {n().title}
              <Show when={more() > 0}>
                <span class="notice-more">{props.catalog.t("panel.notice.more", { count: String(more()) })}</span>
              </Show>
            </span>
            <span class="notice-text">{n().text}</span>
          </div>
          <Show when={n().join}>
            {(j) => (
              <button
                class="pill notice-join"
                title={props.catalog.t("today.joinWith", { service: SERVICE_NAMES[j().service] })}
                onClick={() => {
                  join(j());
                  props.dismiss();
                }}
              >
                {props.catalog.t("today.join")}
              </button>
            )}
          </Show>
          <Show when={n().find}>
            <button
              class="pill notice-join"
              onClick={() => {
                void integrationsBridge.openUrl(FIND_MY_URL);
                props.dismiss();
              }}
            >
              {props.catalog.t("push.openFind")}
            </button>
          </Show>
          <Show when={n().settings}>
            {(page) => (
              <button
                class="pill"
                onClick={() => {
                  void settingsBridge.open(page());
                  props.dismiss();
                }}
              >
                {props.catalog.t("panel.notice.open")}
              </button>
            )}
          </Show>
          <button class="icon-button" aria-label={props.catalog.t("panel.notice.dismiss")} title={props.catalog.t("panel.notice.dismiss")} onClick={() => props.dismiss()}>
            <svg viewBox="0 0 24 24">
              <path d="M7.4 6 6 7.4 10.6 12 6 16.6 7.4 18l4.6-4.6 4.6 4.6 1.4-1.4-4.6-4.6L18 7.4 16.6 6 12 10.6Z" />
            </svg>
          </button>
        </div>
      )}
    </Show>
  );
}
