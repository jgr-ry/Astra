// A note from one of the user's automations ("Battery at 20 %"). It waits in
// the drop until it is dismissed; several stack, newest first.

import { Show, type Accessor, type JSX } from "solid-js";
import { settingsBridge } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import "./notice.css";

export interface Notice {
  id: string;
  /** The rule's name. */
  title: string;
  text: string;
  /** A Settings page that goes with it ("updates"): a button opens it. */
  settings?: string;
}

export function noticeView(catalog: Catalog, notices: Accessor<Notice[]>, dismiss: () => void): ViewSpec {
  return {
    id: "notice",
    size: { width: 380, height: 104 },
    render: () => <NoticePanel catalog={catalog} notices={notices} dismiss={dismiss} />,
  };
}

function NoticePanel(props: { catalog: Catalog; notices: Accessor<Notice[]>; dismiss: () => void }): JSX.Element {
  const first = () => props.notices()[0];
  const more = () => props.notices().length - 1;
  return (
    <Show when={first()}>
      {(n) => (
        <div class="notice">
          <span class="notice-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <path d="M13 3 5 13.5h6L10 21l8-10.5h-6Z" />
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
