// The AI's summary of the notifications as a card (state/digest.ts): a
// shimmer while it is asked, the words as they come, who wrote it, and a
// gentle line when it could not be written.

import { Show, type JSX } from "solid-js";
import { AI_NAMES } from "../../shared/ai";
import type { AiProviderId } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { DigestStore } from "../../state/digest";
import { plainSummary } from "./notificationGroups";

export const SPARK_PATH = "M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z";
const X_PATH = "M7.4 6 6 7.4 10.6 12 6 16.6 7.4 18l4.6-4.6 4.6 4.6 1.4-1.4-4.6-4.6L18 7.4 16.6 6 12 10.6Z";

/** The error codes said in their own words; the rest as "could not". */
const KNOWN = ["no-key", "noKey", "disabled", "network", "offline", "empty", "credit", "rateLimited", "overloaded"];

export function DigestCard(props: { catalog: Catalog; store: DigestStore; retry: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`notifications.digest.${k}`, a);
  const s = props.store;
  const errorText = () => {
    const code = s.error() ?? "";
    return t(`error.${KNOWN.includes(code) ? code.replace("noKey", "no-key") : "other"}`);
  };
  const who = () => {
    const p = s.provider();
    return p && p in AI_NAMES ? AI_NAMES[p as AiProviderId] : p;
  };
  return (
    <div class="dg" data-state={s.state()} role="status" aria-live="polite">
      <div class="dg-head">
        <svg class="dg-spark" viewBox="0 0 24 24" aria-hidden="true">
          <path d={SPARK_PATH} />
        </svg>
        <span class="dg-title">{t("title")}</span>
        <Show when={s.count() > 0 && s.state() !== "error"}>
          <span class="dg-count">{t("count", { count: s.count() })}</span>
        </Show>
        <span class="nf-grow" />
        <button class="dg-x" aria-label={t("close")} title={t("close")} onClick={() => s.close()}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d={X_PATH} />
          </svg>
        </button>
      </div>
      <Show when={s.state() === "asking"}>
        <div class="dg-shimmer" aria-label={t("asking")}>
          <i />
          <i />
          <i />
        </div>
      </Show>
      <Show when={s.state() === "writing" || s.state() === "done"}>
        <div class="dg-text scrolls">
          {plainSummary(s.text())}
          <Show when={s.state() === "writing"}>
            <span class="dg-caret" aria-hidden="true" />
          </Show>
        </div>
      </Show>
      <Show when={s.state() === "error"}>
        <div class="dg-error">
          <span>{errorText()}</span>
          <button class="nf-clear" onClick={() => props.retry()}>
            {t("retry")}
          </button>
        </div>
      </Show>
      <Show when={s.state() === "done" && who()}>
        <div class="dg-foot">{t("by", { ai: who()! })}</div>
      </Show>
    </div>
  );
}
