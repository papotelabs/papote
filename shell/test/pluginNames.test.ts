// Architecture guard: core front-end code names no shipped plugin (rule and reading in
// test/pluginNamesScan.ts; the exceptions in test/pluginNamesKnown.ts, whose KNOWN table can only
// shrink). The Rust guard crates/papote-guards/tests/guards/plugin_names.rs has the string-literal
// rule, with its own tables.
//
// Read with the TypeScript compiler API (comments never count). Not seen: a name built at run
// time (`` `${id}.read` ``, a concatenation), a plugin named in a JSON, CSS or Markdown file, a
// word that is a plugin's id only in spirit (a label, a path), and an unquoted property name or
// identifier (`{ files: 1 }`, `files.read()`) except in a table keyed by plugins (an object
// literal with two or more ids among its property names).

import { describe, expect, it } from "vitest";
import { KNOWN, OTHER_SENSE } from "./pluginNamesKnown";
import { checkTables, namedPlugin, namesIn, repoPath, scanSources, shippedIds, type Row } from "./pluginNamesScan";

// The files as text (Vite inlines them; its options must be written out at each call).
const MANIFESTS = import.meta.glob<string>("../../plugins/*/plugin.json", { eager: true, query: "?raw", import: "default" });
// Core production code: the shell, the plugin SDK and the shared plugin code; no tests, no declarations.
const SOURCES = import.meta.glob<string>(
  [
    "../src/**/*.{ts,tsx}", "../../packages/plugin/src/**/*.ts", "../../packages/plugin-common/src/**/*.{ts,mts,mjs}",
    "!**/node_modules/**", "!**/dist/**", "!**/*.d.ts", "!**/*.d.mts", "!**/*.test.{ts,tsx}", "!**/test/**", "!**/tests/**", "!**/__tests__/**",
  ],
  { eager: true, query: "?raw", import: "default" },
);

const IDS = shippedIds(MANIFESTS);

describe("core code names no shipped plugin", () => {
  it("finds the plugins and the files it should", () => {
    expect(IDS.length).toBeGreaterThan(10);
    for (const id of ["files", "git", "dashboard"]) expect(IDS, id).toContain(id);
    expect(IDS).not.toContain("json-editor");
    expect(Object.keys(SOURCES).length).toBeGreaterThan(300);
    expect(Object.keys(SOURCES).some((p) => p.includes("packages/plugin-common/src/"))).toBe(true);
    expect(Object.keys(SOURCES).some((p) => p.includes("packages/plugin/src/"))).toBe(true);
  });

  // It parses every core source with the TypeScript compiler: seconds here, more on a slow CI machine.
  it("names only what the tables allow, and the tables list only what is named", { timeout: 30_000 }, () => {
    expect(checkTables(scanSources(SOURCES, IDS), OTHER_SENSE, KNOWN)).toEqual([]);
  });

  it("has every table file under the scanned folders", () => {
    const files = new Set(Object.keys(SOURCES).map(repoPath));
    expect([...OTHER_SENSE, ...KNOWN].filter((r) => !files.has(r.file)).map((r) => r.file)).toEqual([]);
  });
});

describe("namedPlugin", () => {
  const ids = ["files", "git", "web-search"];

  it("reads the id, and the id then . or __", () => {
    expect(namedPlugin("files", ids)).toBe("files");
    expect(namedPlugin("files.read", ids)).toBe("files");
    expect(namedPlugin("git__status", ids)).toBe("git");
    expect(namedPlugin("web-search.query", ids)).toBe("web-search");
  });

  it("does not read a longer word that only starts like an id", () => {
    for (const text of ["filesystem", "gitignore", "git_status", "git-flow", "Files", "", "a.files"]) expect(namedPlugin(text, ids), text).toBeNull();
  });
});

describe("namesIn finds the uses it should", () => {
  const ids = ["files", "git", "dashboard"];
  const found = (file: string, code: string) => namesIn(file, code, ids).map((h) => `${h.id}:${h.literal}`);

  it("reads values, property names, type positions and the forms of a name", () => {
    const code = [
      "const a = \"files\";",
      "call('git__status', { \"dashboard.panel\": 1 });",
      "type K = \"git.commit\" | \"other\";",
      "const b = { git: 1, files: 2 };",
      "const c = `files.read`;",
      "const d = \"filesystem\" + \"gitignore\";",
    ].join("\n");
    expect(found("a.ts", code)).toEqual(["files:files", "git:git__status", "dashboard:dashboard.panel", "git:git.commit", "files:files.read", "git:git", "files:files"]);
  });

  it("reads the bare names of a table keyed by plugins (two ids or more), once each", () => {
    expect(found("a.ts", "const a = { files: 1, name: 2 };")).toEqual([]);
    expect(found("a.ts", "const a = { git: 1, files: 2 };")).toEqual(["git:git", "files:files"]);
    expect(found("a.ts", "const a = { \"git\": 1, files: 2 };")).toEqual(["git:git", "files:files"]);
    expect(found("a.ts", "const a = { \"git\": 1, \"files\": 2 };")).toEqual(["git:git", "files:files"]);
    expect(found("a.ts", "const a = { git, files, other };")).toEqual(["git:git", "files:files"]);
    expect(found("a.ts", "const a = { git, other: 1 };")).toEqual([]);
    expect(found("a.ts", "interface A { git: string; files: string }")).toEqual([]);
    expect(found("a.ts", "type A = { git: string; files: string };")).toEqual([]);
    expect(found("a.ts", "const { git, files } = x;")).toEqual([]);
  });

  it("skips comments and templates with a substitution", () => {
    const code = [
      "// const x = \"files\";",
      "/* call(\"git.status\") */",
      "/** @example \"dashboard.panel\" */",
      "const a = `files.${name}`;",
      "const b = `${id}.read`;",
      "const c = `git.${x}` + \"git.log\";",
    ].join("\n");
    expect(found("a.ts", code)).toEqual(["git:git.log"]);
  });

  it("reads TSX, attributes included", () => {
    const code = "const v = () => <Tab id=\"files.tree\" title={`git`}>{\"dashboard\"} files.read {/* \"git\" */}</Tab>;";
    expect(found("v.tsx", code)).toEqual(["files:files.tree", "git:git", "dashboard:dashboard"]);
  });

  it("reads .mjs as JavaScript", () => {
    expect(found("b.mjs", "export const x = \"git.log\";")).toEqual(["git:git.log"]);
  });
});

describe("shippedIds and repoPath", () => {
  it("reads the ids, not shared nor examples", () => {
    const text = (id: string) => JSON.stringify({ id });
    const manifests = {
      "../../plugins/git/plugin.json": text("git"),
      "../../plugins/shared/plugin.json": text("shared"),
      "../../plugins/examples/json-editor/plugin.json": text("json-editor"),
    };
    expect(shippedIds(manifests)).toEqual(["git"]);
  });

  it("refuses a manifest with no id, rather than leave its plugin out", () => {
    for (const text of ["{}", "{\"id\":\"\"}", "{\"id\":3}", "null"]) {
      expect(() => shippedIds({ "../../plugins/none/plugin.json": text }), text).toThrow("plugins/none/plugin.json has no id");
    }
    expect(() => shippedIds({ "../../plugins/none/plugin.json": "{" })).toThrow(SyntaxError);
  });

  it("gives repository paths", () => {
    expect(repoPath("../src/a/b.ts")).toBe("shell/src/a/b.ts");
    expect(repoPath("../../packages/plugin/src/x.ts")).toBe("packages/plugin/src/x.ts");
  });
});

describe("checkTables", () => {
  const row = (file: string, ids: string[], why = "why"): Row => ({ file, ids, why });
  const hit = (file: string, id: string, literal = id) => ({ file, id, literal });

  it("passes when every name has a row and every row a name", () => {
    const hits = [hit("shell/src/a.ts", "files"), hit("shell/src/a.ts", "git", "git.log"), hit("shell/src/b.ts", "files")];
    expect(checkTables(hits, [row("shell/src/a.ts", ["files"]), row("shell/src/b.ts", ["files"])], [row("shell/src/a.ts", ["git"])])).toEqual([]);
  });

  it("fails on a name no row covers, naming the file, the id and the literal", () => {
    const problems = checkTables([hit("shell/src/a.ts", "git", "git.log"), hit("shell/src/a.ts", "git", "git.log")], [], []);
    expect(problems).toHaveLength(1);
    expect(problems[0]).toContain("shell/src/a.ts");
    expect(problems[0]).toContain("\"git\"");
    expect(problems[0]).toContain("\"git.log\"");
    expect(problems[0]).toContain("OTHER_SENSE");
  });

  it("fails on a row for another id of the same file", () => {
    expect(checkTables([hit("shell/src/a.ts", "git")], [], [row("shell/src/a.ts", ["files"])])).toHaveLength(2);
  });

  it("fails on a stale row: an id no longer named, or a file gone", () => {
    const hits = [hit("shell/src/a.ts", "files")];
    expect(checkTables(hits, [row("shell/src/a.ts", ["files", "git"])], [])).toEqual([expect.stringContaining("no longer names \"git\"")]);
    expect(checkTables(hits, [row("shell/src/a.ts", ["files"])], [row("shell/src/gone.ts", ["git"])])).toEqual([expect.stringContaining("shell/src/gone.ts")]);
  });

  it("fails on a malformed table", () => {
    const hits = [hit("shell/src/a.ts", "files")];
    expect(checkTables(hits, [row("shell/src/a.ts", ["files"]), row("shell/src/a.ts", ["files"])], [])).toEqual([expect.stringContaining("two rows")]);
    expect(checkTables(hits, [row("shell/src/a.ts", ["files"])], [row("shell/src/a.ts", ["files"])])).toEqual([expect.stringContaining("both tables")]);
    expect(checkTables(hits, [row("shell/src/a.ts", ["files", "files"])], [])).toEqual([expect.stringContaining("twice")]);
    expect(checkTables(hits, [row("shell/src/a.ts", ["files"], " ")], [])).toEqual([expect.stringContaining("no why")]);
    expect(checkTables([], [row("shell/src/a.ts", [])], [])).toEqual([expect.stringContaining("no id")]);
  });
});
