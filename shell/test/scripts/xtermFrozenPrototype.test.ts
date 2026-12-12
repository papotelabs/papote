// xterm under a frozen Object.prototype (scripts/xterm-frozen-prototype.mjs): the desktop app
// freezes it before the page runs, and xterm's bundles then failed to load ("Cannot assign to read
// only property 'toString'"), leaving every terminal on "No terminal session". Each bundle is
// loaded in a child Node process that freezes Object.prototype first, as the app does: the bundle
// as shipped throws, the rewritten one loads.

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";
import { XTERM_PATCHED, isXtermBundle, xtermForFrozenPrototype } from "../../scripts/xterm-frozen-prototype.mjs";

const require = createRequire(import.meta.url);

/** The ESM bundle of `pkg` (its `module` entry, beside the CommonJS `main`). */
function bundleOf(pkg: string): string {
  return require.resolve(pkg).replace(/\.js$/, ".mjs");
}

/** Loads `code` as a module in a fresh Node with Object.prototype frozen; answers its error, or "". */
function loadFrozen(code: string): string {
  const dir = mkdtempSync(join(tmpdir(), "xterm-frozen-"));
  try {
    const file = join(dir, "bundle.mjs");
    writeFileSync(file, code);
    const script = `Object.freeze(Object.prototype); import(${JSON.stringify(pathToFileURL(file).href)}).then(() => {}, (e) => { process.stdout.write(String(e)); });`;
    const r = spawnSync(process.execPath, ["--input-type=module", "-e", script], { encoding: "utf8" });
    if (r.error) throw r.error;
    return `${r.stdout}${r.status === 0 ? "" : r.stderr}`.trim();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

describe("xterm under a frozen Object.prototype", () => {
  for (const pkg of XTERM_PATCHED) {
    it(`${pkg} fails as shipped and loads rewritten`, () => {
      const file = bundleOf(pkg);
      expect(isXtermBundle(file)).toBe(true);
      const code = readFileSync(file, "utf8");
      expect(loadFrozen(code)).toMatch(/Cannot assign to read only property 'toString'/);
      expect(loadFrozen(xtermForFrozenPrototype(code))).toBe("");
    });
  }

  it("refuses a bundle without exactly one assignment", () => {
    expect(() => xtermForFrozenPrototype("let a=1;")).toThrow(/found 0/);
    expect(() => xtermForFrozenPrototype("a.toString=b;c.toString=d;")).toThrow(/found 2/);
  });

  it("leaves other modules alone", () => {
    expect(isXtermBundle("/x/node_modules/@xterm/addon-search/lib/addon-search.mjs")).toBe(false);
    expect(isXtermBundle("/x/node_modules/.pnpm/@xterm+xterm@6.0.0/node_modules/@xterm/xterm/lib/xterm.mjs?v=1")).toBe(true);
  });
});
