// What the editor's Insert menus put in the template (wiki: Prepared conversations › Screens › 3,
// "Template language"): the Papote variables, the blocks, the common filters, and how each goes in
// at the cursor: a variable over the selection, a block around it, a filter inside the expression
// the cursor is in. Also the closing tag a failed check may be fixed with, which the core checks
// before the editor offers it. Pure: no page.

import type { InputKind } from "@bindings/InputKind";
import { pst, type PreparedSettingsKey } from "./preparedSettingsStrings";

/** What one entry inserts: `open`, then the selection (when it `wraps`) or `fill`, then `close`. */
export interface Snippet {
  open: string;
  close: string;
  fill: string;
  /** The selection goes between `open` and `close`; otherwise it is replaced. */
  wraps: boolean;
  /** Selected once inserted, for the person to type over: the first match in what was inserted. */
  focus?: string;
}

/** The text after an insertion, and the range to select (the caret when both are equal). */
export interface Inserted {
  text: string;
  start: number;
  end: number;
}

const variable = (expr: string): Snippet => ({ open: `{{ ${expr} }}`, close: "", fill: "", wraps: false });

/** `{{ expr }}` for a variable. */
export function variableSnippet(expr: string): Snippet {
  return variable(expr);
}

/** The Papote variables, each with its meaning. */
export const PAPOTE_VARIABLES: readonly { name: string; key: PreparedSettingsKey }[] = [
  { name: "workspace", key: "insert.papote.workspace" },
  { name: "folder", key: "insert.papote.folder" },
  { name: "branch", key: "insert.papote.branch" },
  { name: "date", key: "insert.papote.date" },
  { name: "time", key: "insert.papote.time" },
  { name: "selection", key: "insert.papote.selection" },
  { name: "file", key: "insert.papote.file" },
];

export interface BlockEntry {
  label: string;
  snippet: Snippet;
}

/** The blocks: conditions, a loop, literal text, a comment. */
export function blockEntries(): BlockEntry[] {
  return [
    { label: "{% if … %}…{% endif %}", snippet: { open: "{% if condition %}", close: "{% endif %}", fill: "…", wraps: true, focus: "condition" } },
    {
      label: "{% if … %}…{% else %}…{% endif %}",
      snippet: { open: "{% if condition %}", close: "{% else %}…{% endif %}", fill: "…", wraps: true, focus: "condition" },
    },
    { label: "{% for item in … %}…{% endfor %}", snippet: { open: "{% for item in list %}", close: "{% endfor %}", fill: "{{ item }}", wraps: true, focus: "list" } },
    { label: "{% raw %}…{% endraw %}", snippet: { open: "{% raw %}", close: "{% endraw %}", fill: "", wraps: true } },
    { label: pst("insert.block.comment"), snippet: { open: "{# ", close: " #}", fill: "", wraps: true } },
  ];
}

/** The common filters (every MiniJinja one works). */
export const FILTERS: readonly string[] = ['default("none")', "upper", "lower", "trim", 'join(", ")', "length"];

/** What an input's entry inserts: its value; a yes/no's condition around the selection; a list's loop. */
export function inputSnippet(name: string, type: InputKind): Snippet {
  if (type === "bool") return { open: `{% if input.${name} %}`, close: "{% endif %}", fill: "…", wraps: true, focus: "…" };
  if (type === "list") return { open: `{% for item in input.${name} %}`, close: "{% endfor %}", fill: "- {{ item }}\n", wraps: true };
  return variable(`input.${name}`);
}

/** `snippet` put in `value` over the selection `[start, end)`. */
export function insertSnippet(value: string, start: number, end: number, snippet: Snippet): Inserted {
  const selected = value.slice(start, end);
  const body = snippet.wraps && selected !== "" ? selected : snippet.fill;
  const inserted = `${snippet.open}${body}${snippet.close}`;
  const text = value.slice(0, start) + inserted + value.slice(end);
  const at = snippet.focus === undefined ? -1 : inserted.indexOf(snippet.focus);
  if (at >= 0 && snippet.focus !== undefined) return { text, start: start + at, end: start + at + snippet.focus.length };
  // A wrapping block leaves the caret after its body, before its closing tag.
  const caret = start + (snippet.wraps ? snippet.open.length + body.length : inserted.length);
  return { text, start: caret, end: caret };
}

/** The `{{ … }}` the range is inside: where its `}}` starts; null when it is in plain text. */
function expressionEnd(value: string, start: number, end: number): number | null {
  const open = value.lastIndexOf("{{", start);
  if (open < 0) return null;
  const closedBefore = value.indexOf("}}", open + 2);
  if (closedBefore >= 0 && closedBefore < start) return null;
  const close = value.indexOf("}}", Math.max(end, open + 2));
  if (close < 0) return null;
  const reopened = value.indexOf("{{", open + 2);
  return reopened >= 0 && reopened < close ? null : close;
}

/** The filter put in: before the closing `}}` of the expression the cursor is in, else at the cursor. */
export function insertFilter(value: string, start: number, end: number, filter: string): Inserted {
  const close = expressionEnd(value, start, end);
  if (close === null) {
    const piece = `| ${filter}`;
    const text = value.slice(0, end) + piece + value.slice(end);
    return { text, start: end + piece.length, end: end + piece.length };
  }
  let at = close;
  while (at > 0 && value.charAt(at - 1) === " ") at -= 1;
  const piece = ` | ${filter}`;
  const text = value.slice(0, at) + piece + value.slice(at);
  return { text, start: at + piece.length, end: at + piece.length };
}

/** The range of line `line` (from 1) in `value`, its newline left out; the last line past the end. */
export function lineRange(value: string, line: number): { start: number; end: number } {
  let start = 0;
  for (let n = 1; n < line; n += 1) {
    const next = value.indexOf("\n", start);
    if (next < 0) return { start: value.length, end: value.length };
    start = next + 1;
  }
  const next = value.indexOf("\n", start);
  return { start, end: next < 0 ? value.length : next };
}

const BLOCKS: readonly { open: RegExp; close: RegExp; tag: string }[] = [
  { open: /\{%-?\s*if\b/g, close: /\{%-?\s*endif\b/g, tag: "{% endif %}" },
  { open: /\{%-?\s*for\b/g, close: /\{%-?\s*endfor\b/g, tag: "{% endfor %}" },
  { open: /\{%-?\s*raw\b/g, close: /\{%-?\s*endraw\b/g, tag: "{% endraw %}" },
];

/**
 * The closing tags that might fix a template that fails: one per kind of block opened more often
 * than closed. Only a guess to try: the editor offers one once the core found the text valid with it.
 */
export function closingCandidates(prompt: string): string[] {
  const count = (re: RegExp) => prompt.match(re)?.length ?? 0;
  return BLOCKS.filter((b) => count(b.open) > count(b.close)).map((b) => b.tag);
}

/** An env variable's name as the core reads it: letters, digits and `_`, not starting with a digit. */
export function validEnvName(name: string): boolean {
  return /^[A-Za-z_][A-Za-z0-9_]*$/.test(name);
}
