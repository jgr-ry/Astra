// «Para programar» (crates/astra-app/src/dev.rs, `astra://dev`): the local
// development servers up now and the builds going on (or just ended), for
// the closed island («cargo (astra) · 0:42», a green dot and «:5173») and
// the panel's «Programación» page (views/Dev.tsx).
//
// In a plain browser `?dev` fakes two servers, a build going on with
// `astra run` (its progress) and one that failed with three errors;
// `?dev=servers` only the servers, `?dev=build` only the build going on.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { codeBridge, IS_TAURI, on, type DevBuild, type DevNow, type DevServer } from "../shared/bridge";
import type { Activity } from "../bodies/bubble/Activity";

type T = (k: string, a?: Record<string, string | number>) => string;

export interface DevStore {
  now: Accessor<DevNow>;
  /** Ticks every second while a build runs (for its clock). */
  clock: Accessor<number>;
  open(port: number): void;
  copy(port: number): Promise<boolean>;
  /** «Parar» (after «¿Seguro?»). */
  stop(pid: number, port: number): Promise<boolean>;
  openError(id: string, index: number): Promise<boolean>;
}

const EMPTY: DevNow = { servers: [], builds: [] };

/** "0:42", "1:02:03". */
export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** «cargo (astra)», or the command when no project is known (as Rust's `label_of`). */
export function buildLabel(b: Pick<DevBuild, "tool" | "project" | "command">): string {
  return b.project ? `${b.tool} (${b.project})` : b.command;
}

/** The build the island shows: the newest one going on. */
export function runningBuild(builds: DevBuild[]): DevBuild | null {
  const running = builds.filter((b) => b.state === "running");
  return running.length ? running.reduce((a, b) => (b.startedMs > a.startedMs ? b : a)) : null;
}

/** How far a build is (0–1), when its tool says (cargo's 47/120). */
export function buildFraction(b: Pick<DevBuild, "progress">): number | null {
  const p = b.progress;
  return p && p[1] > 0 ? Math.min(1, Math.max(0, p[0] / p[1])) : null;
}

/** What the closed island shows of a build going on: its label and how long. */
export function buildActivity(b: DevBuild | null, now: number): Omit<Extract<Activity, { kind: "dev" }>, "kind"> | null {
  if (!b) return null;
  return { what: "build", action: b.action, label: buildLabel(b), text: elapsed(now - b.startedMs), done: buildFraction(b) };
}

/** What it shows of the servers up: the first one's name and port (+N more). */
export function serverActivity(servers: DevServer[]): Omit<Extract<Activity, { kind: "dev" }>, "kind"> | null {
  if (!servers.length) return null;
  const first = servers[0];
  const more = servers.length - 1;
  return { what: "server", action: null, label: first.project ?? first.name, text: more > 0 ? `:${first.port} +${more}` : `:${first.port}`, done: null };
}

/** The word for what a build does: «Compilando», «Probando», «Revisando». */
export function actionWord(t: T, b: Pick<DevBuild, "action">): string {
  return t(`dev.action.${b.action}`);
}

function sample(kind: string | null, now: number): DevNow {
  const servers: DevServer[] = [
    { pid: 4120, port: 5173, ports: [5173], name: "vite", runtime: "node", project: "tienda", title: "Tienda · Inicio", onNetwork: false, sinceMs: now - 25 * 60_000 },
    { pid: 5208, port: 8000, ports: [8000], name: "uvicorn", runtime: "python", project: "api", title: null, onNetwork: true, sinceMs: now - 3 * 60_000 },
  ];
  const running: DevBuild = {
    id: "b7", pid: 8812, tool: "cargo", action: "build", command: "cargo build", project: "astra", startedMs: now - 42_000, state: "running",
    endedMs: null, code: null, detailed: true, progress: [47, 120], errors: 0, warnings: 1, diagnostics: [],
  };
  const failed: DevBuild = {
    id: "b6", pid: 7710, tool: "npm", action: "build", command: "npm run build", project: "tienda", startedMs: now - 6 * 60_000, state: "failed",
    endedMs: now - 5 * 60_000 - 41_000, code: 2, detailed: true, progress: null, errors: 3, warnings: 0,
    diagnostics: [
      { file: "src/cart/Cart.tsx", line: 42, col: 7, message: "Type 'string' is not assignable to type 'number'.", code: "TS2322", severity: "error" },
      { file: "src/api.ts", line: 118, col: 15, message: "Cannot find name 'fetchOrders'.", code: "TS2304", severity: "error" },
      { file: "src/pages/Checkout.tsx", line: 9, col: 1, message: "'useMemo' is declared but its value is never read.", code: "TS6133", severity: "error" },
    ],
  };
  if (kind === "servers") return { servers, builds: [] };
  if (kind === "build") return { servers: [], builds: [running] };
  return { servers, builds: [failed, running] };
}

export function createDevStore(): DevStore {
  const [now, setNow] = createSignal<DevNow>(EMPTY);
  const [clock, setClock] = createSignal(Date.now());
  let ticker: number | undefined;
  const take = (n: DevNow | null) => {
    const next = n ?? EMPTY;
    setNow(next);
    const running = next.builds.some((b) => b.state === "running");
    if (running && ticker === undefined) {
      setClock(Date.now());
      ticker = window.setInterval(() => setClock(Date.now()), 1000);
    } else if (!running && ticker !== undefined) {
      window.clearInterval(ticker);
      ticker = undefined;
    }
  };
  const off = on<DevNow>("astra://dev", take);
  if (IS_TAURI) void codeBridge.now().then((n) => n && take(n));
  onCleanup(() => {
    void off.then((f) => f());
    if (ticker !== undefined) window.clearInterval(ticker);
  });

  const fake = !IS_TAURI ? new URLSearchParams(location.search).get("dev") : null;
  if (fake !== null) take(sample(fake || null, Date.now()));

  return {
    now,
    clock,
    open: (port) => {
      if (IS_TAURI) void codeBridge.open(port);
      else window.open(`http://localhost:${port}/`, "_blank", "noopener");
    },
    async copy(port) {
      if (!IS_TAURI) return navigator.clipboard?.writeText(`http://localhost:${port}/`).then(() => true, () => false) ?? false;
      const r = await codeBridge.copy(port);
      return r.ok && r.value;
    },
    async stop(pid, port) {
      if (!IS_TAURI) {
        setNow({ ...now(), servers: now().servers.filter((s) => !(s.pid === pid && s.port === port)) });
        return true;
      }
      return (await codeBridge.stop(pid, port)).ok;
    },
    async openError(id, index) {
      if (!IS_TAURI) return true;
      return (await codeBridge.openError(id, index)).ok;
    },
  };
}
