// Completion and signature help, as data (wiki: Code editor widget, "Extension points"): reading
// what the `completion` and `signature` slots answer, and the small text work they need (a
// snippet's template, where an accepted proposal goes, the call the cursor is in). No DOM and no
// CodeMirror view here; anything malformed is left out, never thrown, as extensionItems.ts does.

import type { Text } from "@codemirror/state";
import { COMPLETION_KINDS, type CompletionKind } from "@papote/plugin";
import { isRecord } from "../api/patch";
import { MAX_ITEMS, MAX_TEXT, contributorOf, posOf, str, whole, type Frame } from "./extensionItems";

/* ---------- Completion ---------- */

/** The characters that open a completion by themselves; the slot's `trigger` names the one typed. */
export const COMPLETION_TRIGGERS: readonly string[] = [".", ":", "<", "\"", "'", "/", "@"];

/** Whether typing `ch` opens a completion. */
export function isCompletionTrigger(ch: string): boolean {
  return COMPLETION_TRIGGERS.includes(ch);
}

/** One proposal, read and placed in the buffer it was computed for. */
export interface CompletionOption {
  plugin: string;
  priority: number;
  label: string;
  kind: CompletionKind;
  detail: string | null;
  /** Markdown, drawn without HTML. */
  documentation: string | null;
  insertText: string;
  snippet: boolean;
  /** What the typed prefix is matched against. */
  filterText: string;
  sortText: string;
  /** Its `range`, in the buffer; null: the word before the cursor. */
  from: number | null;
  to: number | null;
}

/** The `completion` slot's answer: `answered` is false when no contributor said anything; `incomplete`: ask again as the word grows. */
export interface CompletionList {
  options: CompletionOption[];
  incomplete: boolean;
  answered: boolean;
}

const KINDS: ReadonlySet<unknown> = new Set<CompletionKind>(COMPLETION_KINDS);

/** The proposals of the `completion` slot's results at the buffer now, in the order they are offered (`sortText`, else `label`). */
export function completionsOf(results: readonly unknown[], frame: Frame): CompletionList {
  let answered = false;
  let incomplete = false;
  const found: CompletionOption[] = [];
  for (const r of results) {
    const by = contributorOf(r, true);
    if (by?.slot !== "completion" || !isRecord(r) || !Array.isArray(r.items)) continue;
    answered = true;
    if (r.incomplete === true) incomplete = true;
    for (const item of r.items.slice(0, MAX_ITEMS)) {
      const label = isRecord(item) ? str(item.label, 500) : null;
      if (!isRecord(item) || !label) continue;
      const range = isRecord(item.range) ? item.range : null;
      const from = range ? posOf(frame, range.from) : null;
      const to = range ? posOf(frame, range.to, -1) : null;
      const placed = from !== null && to !== null;
      found.push({
        plugin: by.plugin,
        priority: by.priority,
        label,
        kind: KINDS.has(item.kind) ? (item.kind as CompletionKind) : "text",
        detail: str(item.detail, 500),
        documentation: str(item.documentation, 20_000),
        insertText: typeof item.insertText === "string" ? item.insertText.slice(0, MAX_TEXT) : label,
        snippet: item.snippet === true,
        filterText: str(item.filterText, 500) ?? label,
        sortText: str(item.sortText, 500) ?? label,
        from: placed ? from : null,
        to: placed ? Math.max(from, to) : null,
      });
    }
  }
  // Best contributor first, so a proposal two of them make is kept once, theirs.
  found.sort((a, b) => b.priority - a.priority);
  const seen = new Set<string>();
  const options = found.filter((o) => {
    const key = `${o.label}\u0000${o.insertText}\u0000${o.snippet}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  options.sort((a, b) => (a.sortText < b.sortText ? -1 : a.sortText > b.sortText ? 1 : b.priority - a.priority));
  return { options, incomplete, answered };
}

/**
 * Where an accepted proposal goes: its own `range` (relative to the word the list was asked at, so
 * it follows what was typed since) or the word. `from`/`to` are the word's start and the cursor now;
 * `askedFrom`/`askedAt` the word's start and the cursor when asked.
 */
export function placeOf(option: Pick<CompletionOption, "from" | "to">, now: { from: number; to: number }, asked: { from: number; at: number }, length: number): { from: number; to: number } {
  const from = option.from === null ? now.from : Math.max(0, Math.min(length, now.from + (option.from - asked.from)));
  const end = option.to === null ? now.to : now.to + (option.to - asked.at);
  return { from, to: Math.max(from, Math.min(length, end)) };
}

/**
 * An LSP-style snippet (`$1`, `${2:name}`, `${3|a,b|}`, `$0`, `\$`) as CodeMirror's template syntax
 * (`${1}`, `${2:name}`): a choice keeps its first value, the final stop `$0` is the last field, a
 * variable (`${TM_FILENAME}`) is its default text or nothing.
 */
export function snippetTemplate(text: string): string {
  let out = "";
  let i = 0;
  const field = (n: string, dflt?: string): string => {
    const index = n === "0" ? "9999" : n;
    return dflt ? `\${${index}:${dflt}}` : `\${${index}}`;
  };
  while (i < text.length) {
    const c = text[i] ?? "";
    if (c === "\\" && i + 1 < text.length && "$}\\".includes(text[i + 1] ?? "")) {
      out += text[i + 1] ?? "";
      i += 2;
    } else if (c === "$") {
      const bare = /^\$(\d+)/.exec(text.slice(i));
      const braced = /^\$\{(?:(\d+)|([A-Za-z_]\w*))(?::((?:\\.|[^}\\])*)|\|((?:\\.|[^}\\])*)\|)?\}/.exec(text.slice(i));
      if (bare?.[1] !== undefined) {
        out += field(bare[1]);
        i += bare[0].length;
      } else if (braced) {
        const [all, n, , dflt, choices] = braced;
        const first = (choices ?? "").split(",")[0] ?? "";
        const shown = (dflt ?? first).replace(/\\(.)/g, "$1").replace(/[{}]/g, "");
        out += n === undefined ? shown : field(n, shown);
        i += all.length;
      } else {
        i += 1; // A `$name` variable: nothing.
        i += /^[A-Za-z_]\w*/.exec(text.slice(i))?.[0].length ?? 0;
      }
    } else {
      out += c;
      i += 1;
    }
  }
  return out;
}

/* ---------- Signature help ---------- */

/** A piece of a signature's label; the active parameter's is `active`. */
export interface SignaturePart {
  text: string;
  active: boolean;
}

/** One signature of the call, its label cut around the active parameter. */
export interface SignatureView {
  parts: SignaturePart[];
  /** Markdown. */
  documentation: string | null;
  /** The active parameter's, Markdown. */
  parameterDocumentation: string | null;
}

/** The signatures of the call, and the one shown first. */
export interface SignatureHelp {
  plugin: string;
  signatures: SignatureView[];
  active: number;
}

/** A parameter's `[start, end)` in `label`: given as offsets, or found as a text after the previous one; null when it is neither. */
function parameterSpan(label: string, params: readonly unknown[], index: number): [number, number] | null {
  let from = Math.max(0, label.indexOf("(") + 1);
  for (let i = 0; i <= index; i++) {
    const p = params[i];
    const l = isRecord(p) ? p.label : undefined;
    let span: [number, number] | null = null;
    if (Array.isArray(l) && l.length === 2 && whole(l[0]) && whole(l[1])) {
      span = l[0] >= 0 && l[0] <= l[1] && l[1] <= label.length ? [l[0], l[1]] : null;
    } else if (typeof l === "string" && l !== "") {
      const at = label.indexOf(l, from);
      span = at >= 0 ? [at, at + l.length] : null;
    }
    if (i === index) return span;
    if (span) from = span[1];
  }
  return null;
}

/** A signature's label as parts, the parameter at `active` (0-based) marked; no part is marked when it names none. */
export function signatureParts(label: string, parameters: unknown, active: unknown): SignaturePart[] {
  const params = Array.isArray(parameters) ? parameters : [];
  const span = whole(active) && active >= 0 && active < params.length ? parameterSpan(label, params, active) : null;
  if (!span || span[0] === span[1]) return [{ text: label, active: false }];
  return [
    ...(span[0] > 0 ? [{ text: label.slice(0, span[0]), active: false }] : []),
    { text: label.slice(span[0], span[1]), active: true },
    ...(span[1] < label.length ? [{ text: label.slice(span[1]), active: false }] : []),
  ];
}

/** The `signature` slot's best answer that has a signature (by priority): its signatures, and the first to show. Null: none. */
export function signaturesOf(results: readonly unknown[]): SignatureHelp | null {
  const answers = results.flatMap((r) => {
    const by = contributorOf(r, true);
    return by?.slot === "signature" && isRecord(r) && Array.isArray(r.items) ? [{ by, r, items: r.items }] : [];
  }).sort((a, b) => b.by.priority - a.by.priority);
  for (const { by, r, items } of answers) {
    const signatures = items.slice(0, 50).flatMap((item: unknown): SignatureView[] => {
      const label = isRecord(item) ? str(item.label, 2000) : null;
      if (!isRecord(item) || !label) return [];
      const params: unknown[] = Array.isArray(item.parameters) ? item.parameters : [];
      const p = whole(item.activeParameter) ? params[item.activeParameter] : undefined;
      return [{
        parts: signatureParts(label, item.parameters, item.activeParameter),
        documentation: str(item.documentation, 20_000),
        parameterDocumentation: isRecord(p) ? str(p.documentation, 20_000) : null,
      }];
    });
    if (!signatures.length) continue;
    const active = whole(r.activeSignature) && r.activeSignature >= 0 && r.activeSignature < signatures.length ? r.activeSignature : 0;
    return { plugin: by.plugin, signatures, active };
  }
  return null;
}

/**
 * The position of the unmatched `(` before `pos`: the call the cursor is in, or null when it is
 * in none (a `)` typed before it closed the call). Only the characters are read (strings and
 * comments are not skipped), within 4000 characters back.
 */
export function callOpen(doc: Text, pos: number): number | null {
  const start = Math.max(0, pos - 4000);
  const text = doc.sliceString(start, pos);
  let depth = 0;
  for (let i = text.length - 1; i >= 0; i--) {
    const c = text[i];
    if (c === ")") depth++;
    else if (c === "(") {
      if (depth === 0) return start + i;
      depth--;
    }
  }
  return null;
}
