// @vitest-environment node
// The start-up bundle (what main.tsx reaches by static imports) holds no CodeMirror: the editor and
// the log widget are loaded on demand. A value import of `@codemirror/*` on that graph fails here,
// with the chain of files that leads to it.

import ts from "typescript";
import { describe, expect, it } from "vitest";

/** Every source file of the shell, by its path from `shell/src` (`ui/App.tsx`). */
const sources = new Map<string, string>(
  Object.entries(import.meta.glob<string>("../src/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true })).map(([path, text]) => [
    path.slice("../src/".length),
    text,
  ]),
);

const ENTRY = "main.tsx";
const SUFFIXES = ["", ".ts", ".tsx", "/index.ts", "/index.tsx"];

/** The specifiers of the value imports and re-exports of `source` (no `import type`, no `import()`). */
function staticSpecifiers(source: string): string[] {
  const file = ts.createSourceFile("source.tsx", source, ts.ScriptTarget.Latest, false, ts.ScriptKind.TSX);
  return file.statements.flatMap((statement) => {
    if (ts.isImportDeclaration(statement) && statement.importClause?.phaseModifier !== ts.SyntaxKind.TypeKeyword) return [textOfSpecifier(statement.moduleSpecifier)];
    if (ts.isExportDeclaration(statement) && statement.moduleSpecifier && !statement.isTypeOnly) return [textOfSpecifier(statement.moduleSpecifier)];
    return [];
  });
}

const textOfSpecifier = (specifier: ts.Expression): string => (ts.isStringLiteral(specifier) ? specifier.text : "");

/** The source file a relative `specifier` names from `file`, as a path from `src`, or null. */
function resolveRelative(file: string, specifier: string): string | null {
  const parts = file.split("/").slice(0, -1);
  for (const part of specifier.split("/")) {
    if (part === "..") parts.pop();
    else if (part !== ".") parts.push(part);
  }
  const base = parts.join("/");
  return SUFFIXES.map((suffix) => base + suffix).find((path) => /\.tsx?$/.test(path) && sources.has(path)) ?? null;
}

/** The chain of files from the entry to the first one with a value import of `@codemirror/*`, or null. */
function chainToCodeMirror(): string[] | null {
  const parents = new Map<string, string | null>([[ENTRY, null]]);
  const queue = [ENTRY];
  const chainTo = (file: string, last: string) => {
    const chain = [last];
    for (let at: string | null | undefined = file; at; at = parents.get(at)) chain.unshift(at);
    return chain;
  };
  for (let file = queue.shift(); file; file = queue.shift()) {
    for (const specifier of staticSpecifiers(sources.get(file) ?? "")) {
      if (specifier.startsWith("@codemirror/")) return chainTo(file, specifier);
      if (!specifier.startsWith(".")) continue;
      const next = resolveRelative(file, specifier);
      if (!next || parents.has(next)) continue;
      parents.set(next, file);
      queue.push(next);
    }
  }
  return null;
}

describe("staticSpecifiers", () => {
  it.each([
    ['import"@codemirror/view";', ["@codemirror/view"]],
    ['const a = 1; import "@codemirror/view";', ["@codemirror/view"]],
    ['import{EditorView}from"@codemirror/view";', ["@codemirror/view"]],
    ['import x, { y } from "./a";\nexport * from "./b";\nexport { z } from \'./c\';', ["./a", "./b", "./c"]],
  ])("finds the value imports of %j", (source, expected) => {
    expect(staticSpecifiers(source)).toEqual(expected);
  });

  it.each([
    'import type { A } from "@codemirror/view";',
    'import("@codemirror/view");',
    "export const a = 1;\nexport { a as b };",
  ])("skips type-only imports, dynamic imports and exports without a source: %j", (source) => {
    expect(staticSpecifiers(source)).toEqual([]);
  });
});

// The walk parses every file reached from main.tsx and is slow under coverage.
const GRAPH_WALK_TIMEOUT_MS = 30_000;

describe("start-up imports", () => {
  it("reads the entry", () => {
    expect(sources.has(ENTRY)).toBe(true);
  });

  it("main.tsx reaches no @codemirror module by a static import", () => {
    const chain = chainToCodeMirror();
    expect(chain ? `CodeMirror at start-up: ${chain.join(" -> ")}` : null).toBeNull();
  }, GRAPH_WALK_TIMEOUT_MS);
});
