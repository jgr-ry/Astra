// The handful of controls Settings is built from, Apple-style: a page with
// its header, grouped rows (with details behind an ⓘ), a switch, a segmented
// control with a sliding thumb, a select, a button.

import { createContext, createEffect, createSignal, For, onCleanup, onMount, Show, useContext, type Accessor, type JSX } from "solid-js";
import type { PageLook } from "./icons";

/** The page on show (Settings.tsx): its header draws its tile. */
export const PageLookContext = createContext<Accessor<PageLook | null>>(() => null);

/** Words the controls say themselves, in the user's language (Settings and
 *  the setup provide them): the ⓘ button's name. */
export const ControlWords = createContext<{ moreInfo: (name: string) => string } | null>(null);

let ids = 0;
/** An id for aria-controls / aria-labelledby, unique in the window. */
export const uid = (prefix: string) => `${prefix}-${++ids}`;

/** A page's tile: its colour with the glyph in white (the sidebar's, larger). */
export function Tile(props: { look: PageLook; size?: "small" | "large" }): JSX.Element {
  return (
    <span class="tile" data-size={props.size ?? "small"} style={{ "--tile": props.look.color }} aria-hidden="true">
      <svg viewBox="0 0 24 24">
        <path d={props.look.icon} />
      </svg>
    </span>
  );
}

export function Page(props: { title: string; subtitle?: string; children: JSX.Element }): JSX.Element {
  const look = useContext(PageLookContext);
  return (
    <div class="page">
      <header class="page-head">
        <Show when={look()}>{(l) => <Tile look={l()} size="large" />}</Show>
        <div class="page-head-text">
          <h1 class="page-title">{props.title}</h1>
          <Show when={props.subtitle}>
            <p class="page-subtitle">{props.subtitle}</p>
          </Show>
        </div>
      </header>
      {props.children}
    </div>
  );
}

/** Which folding groups the user opened or closed, while Settings is open: a
 *  page come back to is as it was left. */
const folds = new Map<string, boolean>();

const FoldArrow = () => (
  <svg viewBox="0 0 12 12" aria-hidden="true">
    <path d="M4.5 2.5 8 6l-3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
  </svg>
);

/** Rounded group of rows, with an optional caption above and a note below.
 *  `fold` is for a long list: only its title (and `summary`, how it stands)
 *  shows until it is opened. */
export function Group(props: { title?: string; note?: string; fold?: "open" | "closed"; summary?: string; children: JSX.Element }): JSX.Element {
  if (props.fold) {
    return (
      <section class="group-wrap group-wrap-fold">
        <details class="group howto-details" open={folds.get(props.title ?? "") ?? props.fold === "open"} onToggle={(e) => folds.set(props.title ?? "", e.currentTarget.open)}>
          <summary class="howto-summary">
            <h2 class="group-title">{props.title}</h2>
            <Show when={props.summary}>
              <span class="fold-summary">{props.summary}</span>
            </Show>
            <FoldArrow />
          </summary>
          <div class="howto-body">
            {props.children}
            <Show when={props.note}>
              <p class="group-note fold-note">{props.note}</p>
            </Show>
          </div>
        </details>
      </section>
    );
  }
  return (
    <section class="group-wrap">
      <Show when={props.title}>
        <h2 class="group-title">{props.title}</h2>
      </Show>
      <div class="group">{props.children}</div>
      <Show when={props.note}>
        <p class="group-note">{props.note}</p>
      </Show>
    </section>
  );
}

/** A group that opens on demand: how-tos and other reading that would
 *  otherwise fill the page. Closed at first; the browser's own disclosure,
 *  so the keyboard and screen readers know it. */
export function HowTo(props: { title: string; children: JSX.Element }): JSX.Element {
  return (
    <section class="group-wrap">
      <details class="group howto-details">
        <summary class="howto-summary">
          <span>{props.title}</span>
          <FoldArrow />
        </summary>
        <div class="howto-body">{props.children}</div>
      </details>
    </section>
  );
}

/** A setting's row: its label (and a short line under it) on the left, its
 *  control on the right. `info` is the longer story, behind an ⓘ that opens
 *  it under the label: kept, but out of the way. */
export function Row(props: { label: string; description?: string; info?: string; children?: JSX.Element; disabled?: boolean }): JSX.Element {
  const words = useContext(ControlWords);
  const [open, setOpen] = createSignal(false);
  const id = uid("info");
  return (
    <div class="row" data-disabled={props.disabled ? "" : undefined}>
      <div class="row-text">
        <div class="row-head">
          <div class="row-label">{props.label}</div>
          <Show when={props.info}>
            <button
              type="button"
              class="info-button"
              aria-label={words?.moreInfo(props.label) ?? props.label}
              title={words?.moreInfo(props.label) ?? props.label}
              aria-expanded={open()}
              aria-controls={id}
              data-on={open() ? "" : undefined}
              onClick={() => setOpen(!open())}
              onKeyDown={(e) => {
                if (e.key === "Escape" && open()) {
                  e.stopPropagation();
                  setOpen(false);
                }
              }}
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <circle cx="8" cy="8" r="6.6" fill="none" stroke="currentColor" stroke-width="1.3" />
                <path d="M8 7.2v4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                <circle cx="8" cy="4.9" r="0.95" fill="currentColor" />
              </svg>
            </button>
          </Show>
        </div>
        <Show when={props.description}>
          <div class="row-description">{props.description}</div>
        </Show>
        <Show when={props.info && open()}>
          <div class="row-info" id={id}>
            {props.info}
          </div>
        </Show>
      </div>
      <div class="row-control">{props.children}</div>
    </div>
  );
}

/** "›": opens where a thing's own settings are (its name says where). */
export function Chevron(props: { label: string; onClick: () => void }): JSX.Element {
  return (
    <button type="button" class="chevron-button" aria-label={props.label} title={props.label} onClick={() => props.onClick()}>
      <svg viewBox="0 0 12 12" aria-hidden="true">
        <path d="M4.5 2.5 8 6l-3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>
  );
}

export function Toggle(props: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }): JSX.Element {
  return (
    <button
      class="toggle"
      role="switch"
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      data-on={props.checked ? "" : undefined}
      onClick={() => props.onChange(!props.checked)}
    >
      <span class="toggle-thumb" />
    </button>
  );
}

export interface Option<T extends string> {
  value: T;
  label: string;
  disabled?: boolean;
}

/** Segmented control; the thumb slides to the chosen segment. */
export function Segmented<T extends string>(props: { value: T; options: Option<T>[]; onChange: (v: T) => void; label: string }): JSX.Element {
  let box!: HTMLDivElement;
  const [thumb, setThumb] = createSignal({ x: 0, w: 0 });
  const place = () => {
    const i = props.options.findIndex((o) => o.value === props.value);
    const el = box?.children[i + 1] as HTMLElement | undefined;
    if (el) setThumb({ x: el.offsetLeft, w: el.offsetWidth });
  };
  onMount(() => {
    requestAnimationFrame(place);
    // The control reflows (a narrower window, a larger text size): the thumb follows.
    if (typeof ResizeObserver !== "undefined") {
      const ro = new ResizeObserver(() => place());
      ro.observe(box);
      onCleanup(() => ro.disconnect());
    }
  });
  createEffect(() => {
    void props.value;
    void props.options.length;
    place();
  });
  return (
    <div class="segmented" ref={box} role="radiogroup" aria-label={props.label}>
      <span class="segmented-thumb" style={{ transform: `translateX(${thumb().x}px)`, width: `${thumb().w}px` }} />
      <For each={props.options}>
        {(o) => (
          <button
            role="radio"
            aria-checked={o.value === props.value}
            data-on={o.value === props.value ? "" : undefined}
            disabled={o.disabled}
            onClick={() => props.onChange(o.value)}
          >
            {o.label}
          </button>
        )}
      </For>
    </div>
  );
}

export function Select<T extends string>(props: { value: T; options: Option<T>[]; onChange: (v: T) => void; label: string }): JSX.Element {
  return (
    <div class="select">
      <select aria-label={props.label} value={props.value} onChange={(e) => props.onChange(e.currentTarget.value as T)}>
        {/* `selected` on each option too: when the options are rebuilt (a new
            snapshot), fresh <option>s would otherwise show the first one. */}
        <For each={props.options}>
          {(o) => (
            <option value={o.value} selected={o.value === props.value}>
              {o.label}
            </option>
          )}
        </For>
      </select>
      <svg viewBox="0 0 12 12" aria-hidden="true">
        <path d="M3.6 4.6 6 2.4l2.4 2.2M3.6 7.4 6 9.6l2.4-2.2" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </div>
  );
}

/** A slider that saves when let go (and with the keyboard, on each step). */
export function Slider(props: {
  value: number;
  min: number;
  max: number;
  step: number;
  label: string;
  /** The value as words ("40 %"), shown beside it and read out. */
  format: (v: number) => string;
  disabled?: boolean;
  onCommit: (v: number) => void;
}): JSX.Element {
  const [live, setLive] = createSignal<number | null>(null);
  const value = () => live() ?? props.value;
  const fill = () => ((value() - props.min) / (props.max - props.min)) * 100;
  return (
    <div class="slider" data-disabled={props.disabled ? "" : undefined}>
      <input
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={value()}
        disabled={props.disabled}
        aria-label={props.label}
        aria-valuetext={props.format(value())}
        style={{ "--fill": `${fill()}%` }}
        onInput={(e) => setLive(Number(e.currentTarget.value))}
        onChange={(e) => {
          setLive(null);
          props.onCommit(Number(e.currentTarget.value));
        }}
      />
      <span class="slider-value" aria-hidden="true">
        {props.format(value())}
      </span>
    </div>
  );
}

/** Runs a change that moves the focused control in the page (a row moved up
 *  or down): moving an element blurs it, and a keyboard user was left at the
 *  top of the window. It gets the focus back, or, now disabled at the top or
 *  the bottom, the next enabled button beside it. */
export function keepingFocus(change: () => void): void {
  const el = document.activeElement as HTMLElement | null;
  change();
  if (!el || el === document.body) return;
  requestAnimationFrame(() => {
    if (!el.isConnected || document.activeElement === el) return;
    if (!(el as HTMLButtonElement).disabled) return el.focus();
    const near = [...(el.parentElement?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b !== el && !b.disabled);
    near?.focus();
  });
}

/** `label` names a button whose face is a symbol (↑, ↓): a screen reader says it instead. */
export function Button(props: { onClick: () => void; children: JSX.Element; kind?: "primary" | "plain" | "danger"; disabled?: boolean; label?: string }): JSX.Element {
  return (
    <button class="button" data-kind={props.kind ?? "plain"} disabled={props.disabled} aria-label={props.label} title={props.label} onClick={() => props.onClick()}>
      {props.children}
    </button>
  );
}

/** A page for something that is on its way: says what it will do, honestly. */
export function ComingSoon(props: { title: string; text: string; soon: string }): JSX.Element {
  return (
    <Page title={props.title}>
      <div class="soon">
        <span class="soon-badge">{props.soon}</span>
        <p>{props.text}</p>
      </div>
    </Page>
  );
}

/** A secret typed in (a key, a token): never shown back; saved, replaced or removed. */
export function SecretField(props: { placeholder: string; present: boolean; onSave: (v: string) => Promise<void>; t: (k: string) => string; plain?: boolean }): JSX.Element {
  const [value, setValue] = createSignal("");
  const save = async (v: string) => {
    await props.onSave(v);
    setValue("");
  };
  return (
    <div class="row">
      <input
        class="field"
        type={props.plain ? "url" : "password"}
        autocomplete="off"
        spellcheck={false}
        placeholder={props.present ? props.t("integrations.replace") : props.placeholder}
        value={value()}
        onInput={(e) => setValue(e.currentTarget.value)}
        onKeyDown={(e) => e.key === "Enter" && value().trim() && void save(value())}
      />
      <Button kind="primary" disabled={!value().trim()} onClick={() => void save(value())}>
        {props.t("ai.save")}
      </Button>
      <Show when={props.present}>
        <Button kind="danger" onClick={() => void save("")}>
          {props.t("ai.remove")}
        </Button>
      </Show>
    </div>
  );
}
