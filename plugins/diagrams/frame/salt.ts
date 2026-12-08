// A PlantUML Salt wireframe (a fenced `salt` block) read into a small tree, drawn as SVG by
// saltSvg.ts. Moved from the shell (shell/src/state/salt.ts, removed in step 6 of wiki: Diagrams
// plugin). Salt has no JavaScript renderer, so this reads the subset the Wiki's prompts ask for:
//
// - `@startsalt` / `@endsalt` around it, optional; `'` starts a comment line.
// - `{` … `}` a group whose rows are lines and whose cells are separated by `|`, the columns lined
//   up as Salt does; `{+` a framed group, `{#` a framed one with lines between cells; any other
//   mark after `{` (`{!`, `{-`, `{*`, `{/`, `{T`) is read as a plain group.
// - Cells: `[Button]`, `"text field"`, `^dropdown^`, `[X] label` / `[ ] label` a checkbox,
//   `(X) label` / `( ) label` a radio button, `.` an empty cell, `--` `..` `==` `~~` alone a
//   separator, anything else text.
//
// Pure and bounded: a hostile block cannot nest past MAX_SALT_DEPTH or grow past MAX_SALT_CELLS.
// Anything this cannot read is an error, and the block stays its source.

export type SaltWidget =
  | { t: "text"; text: string }
  | { t: "button"; text: string }
  | { t: "field"; text: string }
  | { t: "dropdown"; text: string }
  | { t: "check"; checked: boolean; text: string }
  | { t: "radio"; checked: boolean; text: string }
  | { t: "separator" }
  | { t: "empty" };

export type SaltCell = SaltWidget | SaltGroup;

export interface SaltGroup {
  t: "group";
  /** `{+`, `{#`: drawn in a frame. */
  framed: boolean;
  /** `{#`: lines between the cells too. */
  lines: boolean;
  rows: SaltCell[][];
}

export type SaltResult = { ok: true; root: SaltGroup } | { ok: false; message: string };

/** Longest source read; a longer one is not drawn. */
export const MAX_SALT_SOURCE = 20_000;
/** Deepest nesting of groups. */
export const MAX_SALT_DEPTH = 12;
/** Most cells in one wireframe. */
export const MAX_SALT_CELLS = 2000;

const fail = (message: string): SaltResult => ({ ok: false, message });

/** The text between `@startsalt` and `@endsalt` when they are there, comment lines left out. */
function body(source: string): string {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  const start = lines.findIndex((l) => /^\s*@startsalt\b/i.test(l));
  const from = start === -1 ? 0 : start + 1;
  const end = lines.findIndex((l, i) => i >= from && /^\s*@endsalt\b/i.test(l));
  return lines
    .slice(from, end === -1 ? undefined : end)
    .filter((l) => !/^\s*'/.test(l))
    .join("\n");
}

/** A cell's text as a widget. */
export function saltWidget(raw: string): SaltWidget {
  const text = raw.trim();
  if (text === "" || text === ".") return { t: "empty" };
  if (/^(-{2,}|\.{2,}|={2,}|~{2,})$/.test(text)) return { t: "separator" };
  let m = /^\[([ xX])\](?:\s(.*))?$/.exec(text);
  if (m) return { t: "check", checked: m[1] !== " ", text: (m[2] ?? "").trim() };
  m = /^\(([ xX])\)(?:\s(.*))?$/.exec(text);
  if (m) return { t: "radio", checked: m[1] !== " ", text: (m[2] ?? "").trim() };
  m = /^\[(.*)\]$/.exec(text);
  if (m) return { t: "button", text: (m[1] ?? "").trim() };
  m = /^"(.*)"$/.exec(text);
  if (m) return { t: "field", text: m[1] ?? "" };
  // `^first^second^`: a dropdown showing its first item.
  m = /^\^([^^]*)\^(?:.*\^)?$/.exec(text);
  if (m) return { t: "dropdown", text: (m[1] ?? "").trim() };
  return { t: "text", text };
}

interface Building {
  group: SaltGroup;
  row: SaltCell[];
  cell: string;
  /** The cell holds a group already: text after it on the same cell is dropped. */
  nested: boolean;
}

/** What reading a wireframe keeps between characters. */
interface Parser {
  text: string;
  root: SaltGroup;
  stack: Building[];
  cells: number;
  opened: number;
  /** Set when the block cannot be read. */
  error: string | null;
}

const top = (p: Parser): Building => p.stack.at(-1) as Building;

function endCell(p: Parser, b: Building, force: boolean): void {
  if (!b.nested && (force || b.cell.trim() !== "")) {
    b.row.push(saltWidget(b.cell));
    p.cells += 1;
  }
  b.cell = "";
  b.nested = false;
}

function endRow(p: Parser, b: Building): void {
  endCell(p, b, false);
  if (b.row.length > 0) b.group.rows.push(b.row);
  b.row = [];
}

const CLOSING: Record<string, string> = { "[": "]", "(": ")" };

/** Where the widget opened at `i` closes on its line, or -1 when it does not. */
function widgetEnd(text: string, i: number): number {
  const c = text[i] as string;
  const end = text.indexOf(CLOSING[c] ?? c, i + 1);
  const eol = text.indexOf("\n", i + 1);
  return end !== -1 && (eol === -1 || end < eol) ? end : -1;
}

/** A `{` at `i`: opens a group, or the wireframe itself when it is the block's first. */
function openGroup(p: Parser, b: Building, mark: string): void {
  if (b.cell.trim() !== "") endCell(p, b, false);
  if (p.stack.length > MAX_SALT_DEPTH) {
    p.error = "The wireframe nests too deep to draw.";
    return;
  }
  const group: SaltGroup = { t: "group", framed: mark === "+" || mark === "#", lines: mark === "#", rows: [] };
  if (p.opened === 0 && p.stack.length === 1 && p.root.rows.length === 0 && b.row.length === 0) {
    p.root.lines = group.lines;
    p.stack.push({ group: p.root, row: [], cell: "", nested: false });
  } else {
    b.row.push(group);
    p.cells += 1;
    b.nested = true;
    p.stack.push({ group, row: [], cell: "", nested: false });
  }
  p.opened += 1;
}

/** Reads the character at `i` and answers the index of the next one to read. */
function readChar(p: Parser, i: number): number {
  const c = p.text[i] as string;
  const b = top(p);
  if (c === "\"" || c === "[" || c === "^" || c === "(") {
    // A widget's text runs to its closing mark on the line; `|` and braces inside are its text.
    const end = widgetEnd(p.text, i);
    if (end !== -1) {
      b.cell += p.text.slice(i, end + 1);
      return end + 1;
    }
    b.cell += c;
  } else if (c === "{") {
    const mark = p.text[i + 1] ?? "";
    // `-` escaped: unescaped, `!-*` is the range U+0021–U+002A, which takes `"`, `(` and `#` for marks.
    const known = /[+!\-*/T^S#]/.test(mark);
    openGroup(p, b, mark);
    return known ? i + 2 : i + 1;
  } else if (c === "}") {
    if (p.stack.length === 1) p.error = "A `}` closes no group.";
    else {
      endRow(p, b);
      p.stack.pop();
    }
  } else if (c === "|") {
    endCell(p, b, true);
  } else if (c === "\n") {
    endRow(p, b);
  } else {
    b.cell += c;
  }
  return i + 1;
}

/** Reads `source` (a fenced `salt` block's text) into a wireframe, or says why it cannot. */
export function parseSalt(source: string): SaltResult {
  if (source.length > MAX_SALT_SOURCE) return fail("The wireframe is too long to draw.");
  const root: SaltGroup = { t: "group", framed: true, lines: false, rows: [] };
  const p: Parser = {
    text: body(source),
    root,
    stack: [{ group: root, row: [], cell: "", nested: false }],
    cells: 0,
    opened: 0,
    error: null,
  };
  let i = 0;
  while (i < p.text.length) {
    if (p.cells > MAX_SALT_CELLS) return fail("The wireframe has too many cells to draw.");
    i = readChar(p, i);
    if (p.error !== null) return fail(p.error);
  }
  // Groups left open close at the end, as Salt is forgiving about the last brace.
  while (p.stack.length > 1) {
    endRow(p, top(p));
    p.stack.pop();
  }
  endRow(p, top(p));
  if (p.cells === 0) return fail("The wireframe has nothing to draw.");
  return { ok: true, root };
}

/** The most cells of a group's rows: its columns, which every row lines up to. */
export function saltColumns(group: SaltGroup): number {
  return group.rows.reduce((n, row) => Math.max(n, row.length), 1);
}
