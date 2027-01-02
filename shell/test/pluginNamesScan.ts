// The scanner and the table logic of test/pluginNames.test.ts: core front-end code names no
// shipped plugin. The rule, for a string literal in core production code:
// - it names a plugin when its text is exactly a shipped plugin's id, or starts with the id and
//   `.` or `__` (`"files.read"`, `"git__status"`, `"dashboard.panel"`); `"filesystem"` is no match;
// - the literals are found with the TypeScript compiler API (so a comment never counts): string
//   literals and template literals without substitutions, wherever they stand (values, property
//   names, type positions, JSX attributes). A template with `${…}` is not read.
// - a table keyed by plugins also counts: an object literal (never an interface, a type literal or
//   a destructuring pattern) whose property names, identifiers, shorthand and string literals
//   together, include two or more distinct ids. Each of its identifier-written names that is an id
//   is a hit, the name as the literal (`{ anthropic: "Anthropic", openai: "OpenAI" }`); its
//   string-literal names are read by the first rule, so not reported twice. One bare id alone
//   (`{ files: 1 }`, `{ browser }`) is not read: it is mostly another sense.
// The Rust guard (crates/papote-guards/tests/guards/plugin_names.rs) has the string-literal rule;
// the table rule is this guard's alone.

import ts from "typescript";

/** A file's row in an exceptions table: the plugin ids the file names, and why that is allowed. */
export type Row = { file: string; ids: string[]; why: string };

/** One place core code names a plugin: the file (from the repository's top), the id and the literal. */
export type Hit = { file: string; id: string; literal: string };

/**
 * The ids of the shipped plugins in `manifests` (plugin.json texts by path): not `shared` nor
 * `examples`. A manifest that is not JSON or has no id throws, so no plugin is left out in silence.
 */
export function shippedIds(manifests: Record<string, string>): string[] {
  const ids: string[] = [];
  for (const [path, text] of Object.entries(manifests)) {
    if (/\/plugins\/(?:shared|examples)\//.test(`/${path.replace(/^(?:\.\.\/)+/, "")}`)) continue;
    const id: unknown = (JSON.parse(text) as { id?: unknown } | null)?.id;
    if (typeof id !== "string" || id === "") throw new Error(`${path} has no id`);
    ids.push(id);
  }
  return ids.sort();
}

/** The id of the plugin that `text` names, or null: the id itself, or the id then `.` or `__`. */
export function namedPlugin(text: string, ids: readonly string[]): string | null {
  for (const id of ids) {
    if (text === id || text.startsWith(`${id}.`) || text.startsWith(`${id}__`)) return id;
  }
  return null;
}

function parse(path: string, code: string): ts.SourceFile {
  const kind = path.endsWith(".tsx") ? ts.ScriptKind.TSX : path.endsWith(".ts") || path.endsWith(".mts") ? ts.ScriptKind.TS : ts.ScriptKind.JS;
  return ts.createSourceFile(path, code, ts.ScriptTarget.Latest, false, kind);
}

function walk(node: ts.Node, visit: (node: ts.Node) => void): void {
  visit(node);
  ts.forEachChild(node, (child) => {
    walk(child, visit);
  });
}

/** The texts of the string literals and substitution-free templates in `code` (`path` says .ts or .tsx). */
export function literalsOf(path: string, code: string): string[] {
  const out: string[] = [];
  walk(parse(path, code), (node) => {
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) out.push(node.text);
  });
  return out;
}

/**
 * The ids an object literal names as a table keyed by plugins: its identifier-written property
 * names (shorthand included) that are exactly an id, when its property names, identifiers and
 * string literals together, include two or more distinct ids. Else none.
 */
function tableKeys(node: ts.ObjectLiteralExpression, ids: ReadonlySet<string>): string[] {
  const bare: string[] = [];
  const all = new Set<string>();
  for (const member of node.properties) {
    const name = member.name;
    if (name === undefined || !(ts.isIdentifier(name) || ts.isStringLiteral(name))) continue;
    if (!ids.has(name.text)) continue;
    all.add(name.text);
    if (ts.isIdentifier(name)) bare.push(name.text);
  }
  return all.size >= 2 ? bare : [];
}

/** The plugin names in one file's `code`: one hit per literal, then one per plugin-keyed table's bare name. */
export function namesIn(file: string, code: string, ids: readonly string[]): Hit[] {
  const hits: Hit[] = [];
  const idSet = new Set(ids);
  const keyed: Hit[] = [];
  walk(parse(file, code), (node) => {
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
      const id = namedPlugin(node.text, ids);
      if (id !== null) hits.push({ file, id, literal: node.text });
    } else if (ts.isObjectLiteralExpression(node)) {
      for (const id of tableKeys(node, idSet)) keyed.push({ file, id, literal: id });
    }
  });
  return [...hits, ...keyed];
}

/** The repository-relative path of a glob key (`../src/a.ts` → `shell/src/a.ts`, `../../packages/x.ts` → `packages/x.ts`). */
export function repoPath(key: string): string {
  if (key.startsWith("../../")) return key.slice("../../".length);
  return key.startsWith("../") ? `shell/${key.slice("../".length)}` : key;
}

/** Every plugin name in `sources` (texts by glob key). */
export function scanSources(sources: Record<string, string>, ids: readonly string[]): Hit[] {
  return Object.entries(sources).flatMap(([key, code]) => namesIn(repoPath(key), code, ids));
}

const WHAT_TO_DO =
  "Make the code general (a manifest field, a slot, a contract component) rather than name the plugin; " +
  "when the word means something else there, add the file and id to OTHER_SENSE in test/pluginNamesKnown.ts, with why.";

function tableProblems(name: string, rows: readonly Row[]): string[] {
  const problems: string[] = [];
  const seen = new Set<string>();
  for (const row of rows) {
    if (seen.has(row.file)) problems.push(`${name}: ${row.file} has two rows; keep one.`);
    seen.add(row.file);
    if (row.ids.length === 0) problems.push(`${name}: ${row.file} lists no id.`);
    if (new Set(row.ids).size !== row.ids.length) problems.push(`${name}: ${row.file} lists an id twice.`);
    if (row.why.trim() === "") problems.push(`${name}: ${row.file} has no why.`);
  }
  return problems;
}

/**
 * What is wrong between what the code names (`hits`) and the two tables: a malformed table, a
 * plugin named that no row covers, a row whose id its file no longer names (or whose file is gone).
 * Empty when all is well; each message says what to do.
 */
export function checkTables(hits: readonly Hit[], other: readonly Row[], known: readonly Row[]): string[] {
  const problems = [...tableProblems("OTHER_SENSE", other), ...tableProblems("KNOWN", known)];
  for (const row of other) {
    const both = known.find((k) => k.file === row.file);
    for (const id of row.ids) {
      if (both?.ids.includes(id)) problems.push(`${row.file} has ${id} in both tables; one row, in KNOWN.`);
    }
  }
  const rowsFor = (file: string): Row[] => [...other, ...known].filter((r) => r.file === file);
  const reported = new Set<string>();
  for (const hit of hits) {
    const key = `${hit.file}\n${hit.id}`;
    if (reported.has(key) || rowsFor(hit.file).some((r) => r.ids.includes(hit.id))) continue;
    reported.add(key);
    problems.push(`${hit.file} names the plugin "${hit.id}" (literal ${JSON.stringify(hit.literal)}). ${WHAT_TO_DO}`);
  }
  for (const [table, rows] of [["OTHER_SENSE", other], ["KNOWN", known]] as const) {
    for (const row of rows) {
      for (const id of row.ids) {
        if (!hits.some((h) => h.file === row.file && h.id === id)) {
          problems.push(`${table}: ${row.file} no longer names "${id}" (or the file is gone); remove "${id}" from its row.`);
        }
      }
    }
  }
  return problems;
}
