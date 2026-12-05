// The AI's summary of the notifications («Resumir»): asked from the list or
// from «Mientras no estabas», written by Rust with the chat's AI
// (crates/astra-app/src/notif_ai.rs) and streamed here (`astra://digest`).
// Nothing is sent until asked: a click, or — only with «Resumir al volver»
// on — the return after being away.
//
// `?summary` in a plain browser fakes one being written.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, notificationsBridge, on, type DigestEvent } from "../shared/bridge";

export type DigestState = "idle" | "asking" | "writing" | "done" | "error";

export interface DigestStore {
  state: Accessor<DigestState>;
  text: Accessor<string>;
  /** The AI that answered ("anthropic", "openai"…), once done. */
  provider: Accessor<string | null>;
  /** Why it failed ("no-key", "network", "empty"…). */
  error: Accessor<string | null>;
  /** How many notifications went. */
  count: Accessor<number>;
  /** Where it was asked from: the list or the page back after being away. */
  where: Accessor<"list" | "back" | null>;
  ask(where: "list" | "back", sinceMs: number | null, auto: boolean): void;
  close(): void;
  dispose(): void;
}

/** The fake one of a plain browser, written a few words at a time. */
export const FAKE_SUMMARY = "Marta pregunta si bajas a cenar a las 9.\nLucía quiere mover la reunión de mañana a las 10.\n2 correos de facturas (octubre y noviembre) · Teams: mensaje nuevo en #lanzamiento.";

export function createDigestStore(): DigestStore {
  const [state, setState] = createSignal<DigestState>("idle");
  const [text, setText] = createSignal("");
  const [provider, setProvider] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [count, setCount] = createSignal(0);
  const [where, setWhere] = createSignal<"list" | "back" | null>(null);
  let req = 0;
  let fake = 0;

  const unlisten = on<DigestEvent>("astra://digest", (e) => {
    if (e.req !== req) return;
    if (e.kind === "delta") {
      setText((t) => t + e.text);
      setState("writing");
    } else if (e.kind === "done") {
      setProvider(e.provider);
      setState("done");
    } else {
      setError(e.code);
      setState("error");
    }
  });

  const fakeWrite = () => {
    const words = FAKE_SUMMARY.split(/(?<=\s)/);
    let i = 0;
    window.clearInterval(fake);
    fake = window.setInterval(() => {
      if (i >= words.length) {
        window.clearInterval(fake);
        setProvider("anthropic");
        setState("done");
        return;
      }
      setText((t) => t + words[i++]);
      setState("writing");
    }, 45);
  };

  const store: DigestStore = {
    state,
    text,
    provider,
    error,
    count,
    where,
    ask(from, sinceMs, auto) {
      const n = ++req;
      setWhere(from);
      setText("");
      setProvider(null);
      setError(null);
      setState("asking");
      if (!IS_TAURI) {
        setCount(4);
        window.setTimeout(fakeWrite, 500);
        return;
      }
      void notificationsBridge.summarize(n, sinceMs, auto).then((r) => {
        if (n !== req) return;
        if (r.ok) setCount(r.value);
        else {
          setError(r.error);
          setState("error");
        }
      });
    },
    close() {
      req++;
      window.clearInterval(fake);
      if (state() === "asking" || state() === "writing") void notificationsBridge.summaryCancel();
      setState("idle");
      setText("");
      setWhere(null);
    },
    dispose: () => {
      window.clearInterval(fake);
      void unlisten.then((f) => f());
    },
  };
  return store;
}
