// @vitest-environment node
// The start-up bundle (what main.tsx reaches by static imports) holds no CodeMirror: the editor and
// the log widget are loaded on demand. A value import of `@codemirror/*` on that graph fails here,
// with the chain of files that leads to it.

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
const IMPORT_LINE = /(?:^|\n)\s*(import|export)\s+(type\s+)?([^;'"]*?\sfrom\s+)?["']([^"']+)["']/g;

/** The specifiers of the value imports and re-exports of `source` (no `import type`, no `import()`). */
function staticSpecifiers(source: string): string[] {
  const found: string[] = [];
  for (const [, keyword, isType, from, specifier] of source.matchAll(IMPORT_LINE)) {
    if (isType || (keyword === "export" && !from)) continue;
    found.push(specifier ?? "");
  }
  return found;
}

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

describe("start-up imports", () => {
  it("reads the entry", () => {
    expect(sources.has(ENTRY)).toBe(true);
  });

  it("main.tsx reaches no @codemirror module by a static import", () => {
    const chain = chainToCodeMirror();
    expect(chain ? `CodeMirror at start-up: ${chain.join(" -> ")}` : null).toBeNull();
  });
});
