// Every Lucide name the shipped plugins hand the shell to draw, found by reading their sources:
// for test/pluginIconsUsed.test.ts, which holds each one in the shell's icon table (ui/lib/Icon.tsx).
//
// What it reads:
// - plugins/*/plugin.json: every string under a key named `icon`, at any depth (the plugin, its
//   tabs, panels, commands, status items, end actions…).
// - plugins/*/views/** and plugins/*/shared/** (.ts): the string literals of
//   - an `icon:` property's value (`el("ui-button", { icon: "plus" })`, `{ icon: busy ? "x" : "rotate-cw" }`),
//   - `setProp(node, "icon", …)` and a LiveProp named `icon`/`…Icon` set with `.set(…)`,
//   - a constant named with ICON (`KIND_ICONS = { ui: "layout-dashboard" }`, `LABELLED_ICONS = […]`,
//     `WORKTREE_ICON = "folder-git-2"`): its array items or object values; `ICON_…` and `BY_…` maps
//     (`ICON_WORDS`, `BY_ICON`) are keyed by the icon, so their keys,
//   - a local helper whose parameter is named `icon` (`button(key, label, icon)`): that argument at its calls.
// - packages/plugin/src (.ts), the SDK whose views plugins reuse, in the same way.
// A name computed at run time (a profile's icon from the backend, a dashboard's icon the person
// chose, `KIND_ICON[p.kind]`) is not a literal here: the test lists those sources apart.
//
// The files come as text (Vite's `import.meta.glob` with `?raw`, in the test): the shell's
// tsconfig has no Node types.

/** A Lucide name's shape: lowercase words and digits joined by dashes. */
export const LUCIDE_NAME = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;

/** One use: the name and where it was found (`plugins/git/plugin.json`). */
export type IconUse = { name: string; file: string };

/** Every string under a key named `icon` in a parsed manifest, at any depth. */
export function manifestIcons(value: unknown): string[] {
  if (Array.isArray(value)) return value.flatMap(manifestIcons);
  if (value === null || typeof value !== "object") return [];
  const out: string[] = [];
  for (const [key, inner] of Object.entries(value)) {
    if (key === "icon" && typeof inner === "string") out.push(inner);
    else out.push(...manifestIcons(inner));
  }
  return out;
}

/** `code` with its comments blanked (strings and template literals kept), so a comment's example is not a use. */
export function stripComments(code: string): string {
  let out = "";
  let i = 0;
  while (i < code.length) {
    const c = code[i];
    const next = code[i + 1];
    if (c === "/" && next === "/") {
      while (i < code.length && code[i] !== "\n") i += 1;
    } else if (c === "/" && next === "*") {
      const end = code.indexOf("*/", i + 2);
      i = end < 0 ? code.length : end + 2;
      out += " ";
    } else if (c === "\"" || c === "'" || c === "`") {
      const end = stringEnd(code, i);
      out += code.slice(i, end);
      i = end;
    } else {
      out += code.charAt(i);
      i += 1;
    }
  }
  return out;
}

/** The index just past the string literal that opens at `start`. */
function stringEnd(code: string, start: number): number {
  const quote = code[start];
  let i = start + 1;
  while (i < code.length && code[i] !== quote) i += code[i] === "\\" ? 2 : 1;
  return i + 1;
}

/**
 * The end of the expression that starts at `start`: the first `,`, `;` or closing bracket at
 * depth 0, or a line end at depth 0 when `stopAtLine`.
 */
function expressionEnd(code: string, start: number, stopAtLine = false): number {
  let depth = 0;
  let i = start;
  while (i < code.length) {
    const c = code[i];
    if (c === "\"" || c === "'" || c === "`") {
      i = stringEnd(code, i);
      continue;
    }
    if (c === "(" || c === "[" || c === "{") depth += 1;
    else if (c === ")" || c === "]" || c === "}") {
      if (depth === 0) return i;
      depth -= 1;
    } else if (depth === 0 && (c === "," || c === ";" || (stopAtLine && c === "\n"))) return i;
    i += 1;
  }
  return i;
}

/**
 * The plain string literals in `code` (quotes, or a template with no `${`) that can be its value:
 * not an empty one (no icon), nor one compared (`mode === "rebase" ? "git-branch" : …`,
 * `typeof a.icon === "string"`).
 */
export function literals(code: string): string[] {
  const out: string[] = [];
  let i = 0;
  while (i < code.length) {
    const c = code[i];
    if (c === "\"" || c === "'" || c === "`") {
      const end = stringEnd(code, i);
      const body = code.slice(i + 1, end - 1);
      const compared = /[=!]==?\s*$/.test(code.slice(0, i)) || /^\s*[=!]==?/.test(code.slice(end));
      if (body !== "" && !compared && !(c === "`" && body.includes("${"))) out.push(body);
      i = end;
    } else i += 1;
  }
  return out;
}

/** The top-level pieces of a bracketed list whose `(`, `[` or `{` is at `open`, split at its commas. */
function listItems(code: string, open: number): string[] {
  const items: string[] = [];
  let i = open + 1;
  for (;;) {
    const end = expressionEnd(code, i);
    const item = code.slice(i, end).trim();
    if (item !== "") items.push(item);
    if (end >= code.length || code[end] !== ",") return items;
    i = end + 1;
  }
}

/** The key and value of an object entry (`key: value`, `"key": value`); null for a spread or shorthand. */
function entryOf(item: string): { key: string; value: string } | null {
  const m = /^(?:"([^"]*)"|'([^']*)'|([A-Za-z_$][\w$]*))\s*:\s*([\s\S]*)$/.exec(item);
  if (!m) return null;
  return { key: m[1] ?? m[2] ?? m[3] ?? "", value: m[4] ?? "" };
}

/** The names a constant named with ICON holds: its value, its array's items or its object's values (keys for `ICON_…`). */
function constantIcons(code: string, name: string, start: number): string[] {
  let i = start;
  while (i < code.length && /\s/.test(code[i] ?? "")) i += 1;
  const opener = code[i];
  const end = expressionEnd(code, i, true);
  if (opener === "[") return listItems(code, i).flatMap(literals);
  if (opener !== "{") return literals(code.slice(i, end));
  const entries = listItems(code, i).map(entryOf).filter((e) => e !== null);
  // `KIND_ICONS = { kind: icon }` holds icons; `ICON_WORDS`, `BY_ICON = { icon: … }` are keyed by them.
  if (/^BY_|ICONS?_/.test(name)) return entries.map((e) => e.key);
  return entries.flatMap((e) => literals(e.value));
}

/** The index of the parameter named `icon` (or `…Icon`) in a parameter list at `open`; -1 if none. */
function iconParameter(code: string, open: number): number {
  return listItems(code, open).findIndex((p) => /^(?:icon|\w+Icon)\??\s*(?::|=|$)/.test(p));
}

/** The icon names one view source names as literals (see the file's head for the forms read). */
export function sourceIcons(source: string): string[] {
  const code = stripComments(source);
  const out: string[] = [];
  // `icon: …` and `"icon": …` as a property, never `x ? icon : y` (the key follows `{` or `,`).
  for (const m of code.matchAll(/(?<=[{,(]\s*)(?:icon|"icon"|'icon')\s*:/g)) {
    const from = m.index + m[0].length;
    const value = code.slice(from, expressionEnd(code, from));
    // A type (`icon: string`, `icon?: CatalogueIcon`) has no literal; a union of literals is names too.
    out.push(...literals(value));
  }
  for (const m of code.matchAll(/\bsetProp\(/g)) {
    const args = listItems(code, m.index + m[0].length - 1);
    if (args[1] === "\"icon\"" && args[2] !== undefined) out.push(...literals(args[2]));
  }
  for (const m of code.matchAll(/\b(?:icon|\w+Icon)\.set\(/g)) {
    const args = listItems(code, m.index + m[0].length - 1);
    if (args[0] !== undefined) out.push(...literals(args[0]));
  }
  for (const m of code.matchAll(/\b(?:const|let)\s+([A-Z][A-Z0-9_]*)\b[^=;]*=/g)) {
    const name = m[1] ?? "";
    if (/(?:^|_)ICONS?(?:_|$)/.test(name)) out.push(...constantIcons(code, name, m.index + m[0].length));
  }
  // A local helper with an `icon` parameter: `function item(label, icon, run)`, `const button = (key, label, icon) =>`.
  const helpers = new Map<string, number>();
  for (const m of code.matchAll(/\bfunction\s+([A-Za-z_$][\w$]*)\s*(?:<[^>]*>)?\(|\bconst\s+([A-Za-z_$][\w$]*)\s*=\s*\(/g)) {
    const at = iconParameter(code, m.index + m[0].length - 1);
    if (at >= 0) helpers.set(m[1] ?? m[2] ?? "", at);
  }
  for (const [helper, at] of helpers) {
    for (const m of code.matchAll(new RegExp(String.raw`(?<!function\s+)(?<![\w$.])${helper}\(`, "g"))) {
      const arg = listItems(code, m.index + m[0].length - 1)[at];
      if (arg !== undefined && !/^\w+\??\s*:/.test(arg)) out.push(...literals(arg));
    }
  }
  return out;
}

/** The repository-relative path of a glob key (`../../plugins/git/plugin.json` → `plugins/git/plugin.json`). */
function shown(path: string): string {
  return path.replace(/^(?:\.\.\/)+/, "");
}

/**
 * Every icon name in `manifests` (plugin.json texts) and `sources` (view, shared and SDK .ts
 * texts), each keyed by its path. A `.d.ts` is a declaration, not a use, and is skipped.
 */
export function pluginIconUses(manifests: Record<string, string>, sources: Record<string, string>): IconUse[] {
  const uses: IconUse[] = [];
  for (const [path, text] of Object.entries(manifests)) {
    for (const name of manifestIcons(JSON.parse(text))) uses.push({ name, file: shown(path) });
  }
  for (const [path, text] of Object.entries(sources)) {
    if (path.endsWith(".d.ts")) continue;
    for (const name of sourceIcons(text)) uses.push({ name, file: shown(path) });
  }
  return uses;
}

/**
 * The icons of `Candidate::new(id, name, icon, …)` calls in Rust `code` (the Terminal crate's
 * detected profiles): the third argument's literal.
 */
export function candidateIcons(code: string): string[] {
  const clean = stripComments(code);
  return [...clean.matchAll(/\bCandidate::new\(/g)].flatMap((m) => {
    const arg = listItems(clean, m.index + m[0].length - 1)[2];
    return arg === undefined ? [] : literals(arg);
  });
}
