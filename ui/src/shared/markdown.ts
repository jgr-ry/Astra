// The light Markdown the chat's AIs write (bold, italics, lists, code, links, tables),
// parsed into plain data the panel renders as elements: no HTML is ever built
// from the AI's text, so nothing it writes can run in the page.
//
// It is forgiving on purpose: a reply is parsed again with every streamed
// word, so an unclosed code fence or `**` reads as what it will become (code)
// or as plain text, never as an error.

export type Inline =
  | { t: "text"; v: string }
  | { t: "br" }
  | { t: "b"; c: Inline[] }
  | { t: "i"; c: Inline[] }
  | { t: "s"; c: Inline[] }
  | { t: "code"; v: string }
  | { t: "link"; href: string; c: Inline[] };

export type Block =
  | { t: "p"; c: Inline[] }
  | { t: "h"; c: Inline[] }
  | { t: "quote"; c: Inline[] }
  | { t: "list"; ordered: boolean; start: number; items: { level: number; c: Inline[] }[] }
  | { t: "code"; lang: string; v: string; open: boolean }
  | { t: "table"; align: Align[]; head: Inline[][]; rows: Inline[][][] }
  | { t: "hr" };

export type Align = "left" | "center" | "right" | null;

/** Links the panel may open: web pages and e-mail addresses. */
export function safeHref(href: string): string | null {
  const h = href.trim();
  return /^(https?:\/\/[^\s"'<>]+|mailto:[^\s"'<>]+)$/i.test(h) ? h : null;
}

const LIST = /^(\s*)([-*+•]|(\d{1,3})[.)])\s+(.*)$/;
const FENCE = /^\s*(```+|~~~+)\s*([\w#+.-]*)\s*$/;
/** A table's rule under its header: `| --- | :---: | ---: |`. */
const RULE = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;
/** The most columns and rows a table keeps (the rest stays as text). */
const MAX_COLS = 12;
const MAX_ROWS = 200;

/** A table row's cells: split on `|` (not `\|`, not inside `code`), the
 *  outer pipes dropped. */
export function cells(line: string): string[] {
  let s = line.trim();
  if (s.startsWith("|")) s = s.slice(1);
  if (s.endsWith("|") && !s.endsWith("\\|")) s = s.slice(0, -1);
  const out: string[] = [];
  let cur = "";
  let code = false;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "\\" && s[i + 1] === "|") {
      cur += "|";
      i++;
    } else if (c === "`") {
      code = !code;
      cur += c;
    } else if (c === "|" && !code) {
      out.push(cur.trim());
      cur = "";
    } else cur += c;
  }
  out.push(cur.trim());
  return out;
}

function alignOf(rule: string): Align {
  const r = rule.trim();
  const l = r.startsWith(":");
  const e = r.endsWith(":");
  return l && e ? "center" : e ? "right" : l ? "left" : null;
}

export function parseBlocks(text: string): Block[] {
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  const out: Block[] = [];
  let para: string[] = [];
  const flush = () => {
    if (para.length) out.push({ t: "p", c: parseInline(para.join("\n")) });
    para = [];
  };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const fence = FENCE.exec(line);
    if (fence) {
      flush();
      const marker = fence[1];
      const body: string[] = [];
      let open = true;
      for (i++; i < lines.length; i++) {
        if (lines[i].trim().startsWith(marker.slice(0, 3)) && lines[i].trim().replace(/[`~]/g, "") === "") {
          open = false;
          break;
        }
        body.push(lines[i]);
      }
      out.push({ t: "code", lang: fence[2] ?? "", v: body.join("\n"), open });
      continue;
    }
    if (!line.trim()) {
      flush();
      continue;
    }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      flush();
      out.push({ t: "hr" });
      continue;
    }
    const heading = /^\s*#{1,6}\s+(.*)$/.exec(line);
    if (heading) {
      flush();
      out.push({ t: "h", c: parseInline(heading[1].replace(/\s#+\s*$/, "")) });
      continue;
    }
    const quote = /^\s*>\s?(.*)$/.exec(line);
    if (quote) {
      flush();
      const body = [quote[1]];
      while (i + 1 < lines.length && /^\s*>/.test(lines[i + 1])) body.push(lines[++i].replace(/^\s*>\s?/, ""));
      out.push({ t: "quote", c: parseInline(body.join("\n")) });
      continue;
    }
    // A table: a header row with pipes and its rule right under it.
    if (line.includes("|") && i + 1 < lines.length && RULE.test(lines[i + 1]) && lines[i + 1].includes("-")) {
      const head = cells(line);
      const rule = cells(lines[i + 1]);
      if (head.length >= 1 && head.length <= MAX_COLS && (head.length > 1 || line.trim().startsWith("|"))) {
        flush();
        const n = head.length;
        const fit = (row: string[]) => Array.from({ length: n }, (_, k) => parseInline(row[k] ?? ""));
        const rows: Inline[][][] = [];
        let j = i + 2;
        while (j < lines.length && lines[j].trim() && lines[j].includes("|") && rows.length < MAX_ROWS) rows.push(fit(cells(lines[j++])));
        out.push({ t: "table", align: Array.from({ length: n }, (_, k) => (rule[k] ? alignOf(rule[k]) : null)), head: fit(head), rows });
        i = j - 1;
        continue;
      }
    }
    const item = LIST.exec(line);
    if (item) {
      flush();
      const ordered = item[3] !== undefined;
      const list: Extract<Block, { t: "list" }> = { t: "list", ordered, start: ordered ? Number(item[3]) : 1, items: [] };
      let j = i;
      while (j < lines.length) {
        const m = LIST.exec(lines[j]);
        if (m) {
          if ((m[3] !== undefined) !== ordered && m[1].length === 0) break;
          list.items.push({ level: Math.min(3, Math.floor(m[1].replace(/\t/g, "  ").length / 2)), c: parseInline(m[4]) });
          j++;
        } else if (lines[j].trim() && /^\s{2,}/.test(lines[j]) && list.items.length) {
          // A line that continues the item above.
          const last = list.items[list.items.length - 1];
          last.c = [...last.c, { t: "br" }, ...parseInline(lines[j].trim())];
          j++;
        } else break;
      }
      out.push(list);
      i = j - 1;
      continue;
    }
    para.push(line);
  }
  flush();
  return out;
}

const URL_RE = /^https?:\/\/[^\s<>()"']+[^\s<>()"'.,;:!?]/i;

/** Emphasis needs a word boundary outside: snake_case and 2*3*4 stay text. */
function closes(s: string, from: number, marker: string): number {
  let k = s.indexOf(marker, from);
  while (k !== -1) {
    const before = s[k - 1];
    const after = s[k + marker.length];
    const inner = s.slice(from, k);
    if (inner.trim() && before !== " " && (after === undefined || !/[\p{L}\p{N}]/u.test(after))) return k;
    k = s.indexOf(marker, k + 1);
  }
  return -1;
}

const EMPHASIS = [
  ["**", "b"],
  ["__", "b"],
  ["~~", "s"],
  ["*", "i"],
  ["_", "i"],
] as const;

/** Bold, italics or strike-through opening at `i`, with where it closes. */
function emphasisAt(s: string, i: number): { marker: string; kind: "b" | "i" | "s"; end: number } | null {
  const open = i === 0 || !/[\p{L}\p{N}]/u.test(s[i - 1]);
  if (!open) return null;
  for (const [marker, kind] of EMPHASIS) {
    if (!s.startsWith(marker, i)) continue;
    const next = s[i + marker.length];
    if (next === undefined || next === " " || next === "\n" || next === marker[0]) continue;
    const end = closes(s, i + marker.length, marker);
    if (end !== -1) return { marker, kind, end };
  }
  return null;
}

export function parseInline(s: string): Inline[] {
  const out: Inline[] = [];
  let text = "";
  const push = (node: Inline) => {
    if (text) out.push({ t: "text", v: text });
    text = "";
    out.push(node);
  };
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === "\n") {
      push({ t: "br" });
      i++;
      continue;
    }
    if (c === "\\" && i + 1 < s.length && /[\\`*_[\]()~#>+\-.!]/.test(s[i + 1])) {
      text += s[i + 1];
      i += 2;
      continue;
    }
    if (c === "`") {
      const ticks = /^`+/.exec(s.slice(i, i + 16))![0];
      const end = s.indexOf(ticks, i + ticks.length);
      if (end !== -1) {
        push({ t: "code", v: s.slice(i + ticks.length, end).replace(/^ (.*) $/, "$1") });
        i = end + ticks.length;
        continue;
      }
    }
    if (c === "[") {
      const m = /^\[([^\]\n]+)\]\(([^)\s]+)\)/.exec(s.slice(i, i + 2400));
      if (m) {
        const href = safeHref(m[2]);
        if (href) push({ t: "link", href, c: parseInline(m[1]) });
        else text += m[1];
        i += m[0].length;
        continue;
      }
    }
    if ((c === "h" || c === "H") && /^https?:\/\//i.test(s.slice(i, i + 8))) {
      const m = URL_RE.exec(s.slice(i, i + 2400));
      if (m && (i === 0 || /[\s(]/.test(s[i - 1]))) {
        push({ t: "link", href: m[0], c: [{ t: "text", v: m[0] }] });
        i += m[0].length;
        continue;
      }
    }
    if (c === "*" || c === "_" || c === "~") {
      const emphasis = emphasisAt(s, i);
      if (emphasis) {
        push({ t: emphasis.kind, c: parseInline(s.slice(i + emphasis.marker.length, emphasis.end)) });
        i = emphasis.end + emphasis.marker.length;
        continue;
      }
    }
    text += c;
    i++;
  }
  if (text) out.push({ t: "text", v: text });
  return out;
}

/** The text of inline nodes, for copying and reading out. */
export function plain(nodes: Inline[]): string {
  return nodes
    .map((n) => {
      switch (n.t) {
        case "text":
        case "code":
          return n.v;
        case "br":
          return "\n";
        default:
          return plain(n.c);
      }
    })
    .join("");
}
