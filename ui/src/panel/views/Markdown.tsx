// An answer's Markdown as elements (never HTML from the AI's text). Blocks
// that did not change since the last streamed word keep their elements, so
// a long answer does not flicker and a selection in it survives.

import { createMemo, createSignal, For, Match, Switch, type JSX } from "solid-js";
import { parseBlocks, type Block, type Inline } from "../../shared/markdown";

/** Blocks parsed before, by their content: the same block is the same object. */
const SEEN = new Map<string, Block>();

function stable(blocks: Block[]): Block[] {
  return blocks.map((b) => {
    const key = JSON.stringify(b);
    const known = SEEN.get(key);
    if (known) return known;
    if (SEEN.size > 600) SEEN.delete(SEEN.keys().next().value!);
    SEEN.set(key, b);
    return b;
  });
}

export interface MarkdownProps {
  text: string;
  /** Copies a code block; resolves true when it was copied. */
  copy: (text: string) => Promise<boolean>;
  open: (href: string) => void;
  labels: { copy: string; copied: string; code: string };
}

export function Markdown(props: MarkdownProps): JSX.Element {
  const blocks = createMemo(() => stable(parseBlocks(props.text)));
  return (
    <div class="md">
      <For each={blocks()}>{(b) => <BlockView block={b} {...props} />}</For>
    </div>
  );
}

function BlockView(props: MarkdownProps & { block: Block }): JSX.Element {
  const b = props.block;
  const inline = (nodes: Inline[]) => <Inlines nodes={nodes} open={props.open} />;
  switch (b.t) {
    case "p":
      return <p>{inline(b.c)}</p>;
    case "h":
      return <p class="md-h">{inline(b.c)}</p>;
    case "quote":
      return <blockquote>{inline(b.c)}</blockquote>;
    case "hr":
      return <hr />;
    case "list": {
      const items = (
        <For each={b.items}>
          {(item) => <li data-level={item.level || undefined}>{inline(item.c)}</li>}
        </For>
      );
      return b.ordered ? <ol start={b.start}>{items}</ol> : <ul>{items}</ul>;
    }
    case "code":
      return <Code copy={props.copy} open={props.open} labels={props.labels} text={props.text} block={b} />;
    case "table":
      return (
        // Wider than the panel: it scrolls sideways on its own, the answer does not.
        <div class="md-table scrolls-x">
          <table>
            <thead>
              <tr>
                <For each={b.head}>{(c, k) => <th style={{ "text-align": b.align[k()] ?? undefined }}>{inline(c)}</th>}</For>
              </tr>
            </thead>
            <tbody>
              <For each={b.rows}>
                {(row) => (
                  <tr>
                    <For each={row}>{(c, k) => <td style={{ "text-align": b.align[k()] ?? undefined }}>{inline(c)}</td>}</For>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
      );
  }
}

function Code(props: MarkdownProps & { block: Extract<Block, { t: "code" }> }): JSX.Element {
  const [copied, setCopied] = createSignal(false);
  let timer = 0;
  const copy = async () => {
    if (await props.copy(props.block.v)) {
      setCopied(true);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setCopied(false), 1500);
    }
  };
  return (
    <div class="md-code" data-open={props.block.open ? "" : undefined}>
      <div class="md-code-head">
        <span>{props.block.lang || props.labels.code}</span>
        <button class="md-copy" data-done={copied() ? "" : undefined} onClick={() => void copy()}>
          {copied() ? props.labels.copied : props.labels.copy}
        </button>
      </div>
      <pre>
        <code>{props.block.v}</code>
      </pre>
    </div>
  );
}

function Inlines(props: { nodes: Inline[]; open: (href: string) => void }): JSX.Element {
  return (
    <For each={props.nodes}>
      {(n) => (
        <Switch>
          <Match when={n.t === "text" && n}>{(t) => t().v}</Match>
          <Match when={n.t === "br"}>
            <br />
          </Match>
          <Match when={n.t === "code" && n}>{(c) => <code>{c().v}</code>}</Match>
          <Match when={n.t === "b" && n}>
            {(x) => (
              <strong>
                <Inlines nodes={x().c} open={props.open} />
              </strong>
            )}
          </Match>
          <Match when={n.t === "i" && n}>
            {(x) => (
              <em>
                <Inlines nodes={x().c} open={props.open} />
              </em>
            )}
          </Match>
          <Match when={n.t === "s" && n}>
            {(x) => (
              <s>
                <Inlines nodes={x().c} open={props.open} />
              </s>
            )}
          </Match>
          <Match when={n.t === "link" && n}>
            {(l) => (
              <a
                href={l().href}
                title={l().href}
                onClick={(e) => {
                  // Never navigates the panel: the system opens it.
                  e.preventDefault();
                  props.open(l().href);
                }}
              >
                <Inlines nodes={l().c} open={props.open} />
              </a>
            )}
          </Match>
        </Switch>
      )}
    </For>
  );
}
