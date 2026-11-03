// The handful of controls Settings is built from, Apple-style: grouped rows,
// a switch, a segmented control with a sliding thumb, a select, a button.

import { createEffect, createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";

export function Page(props: { title: string; subtitle?: string; children: JSX.Element }): JSX.Element {
  return (
    <div class="page">
      <h1 class="page-title">{props.title}</h1>
      <Show when={props.subtitle}>
        <p class="page-subtitle">{props.subtitle}</p>
      </Show>
      {props.children}
    </div>
  );
}

/** Rounded group of rows, with an optional caption above and a note below. */
export function Group(props: { title?: string; note?: string; children: JSX.Element }): JSX.Element {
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

export function Row(props: { label: string; description?: string; children?: JSX.Element; disabled?: boolean }): JSX.Element {
  return (
    <div class="row" data-disabled={props.disabled ? "" : undefined}>
      <div class="row-text">
        <div class="row-label">{props.label}</div>
        <Show when={props.description}>
          <div class="row-description">{props.description}</div>
        </Show>
      </div>
      <div class="row-control">{props.children}</div>
    </div>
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
        <path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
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
