// @vitest-environment jsdom
// Every scope of Papote's own has words on Settings › Keyboard shortcuts: each `data-key-scope`
// the shell's code sets as written, and each scope of the shell's commands, found here rather than
// copied, so a scope added later without words fails.

import { describe, expect, it } from "vitest";
import { scopeName } from "../src/keys/scopeWords";
import { shellCommands } from "../src/state/shellCommands";

const SOURCES = import.meta.glob<string>("../src/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true });

/** The scopes written as `data-key-scope="<scope>"` in the shell's code. */
function writtenScopes(): string[] {
  return Object.values(SOURCES).flatMap((text) => [...text.matchAll(/data-key-scope="([a-z][\w.-]*)"/g)].map((m) => m[1] ?? ""));
}

describe("Papote's own key scopes", () => {
  it("each has words, never its raw id", () => {
    const written = writtenScopes();
    expect(written.length).toBeGreaterThan(2);
    const scopes = new Set([...written, ...shellCommands("dev").map((c) => c.def.scope)]);
    expect(scopes).toContain("tab-strip");
    for (const scope of scopes) expect(scopeName(scope, []), scope).not.toBe(scope);
    expect(scopeName("tab-strip", [])).toBe("Workspace tabs");
  });
});
