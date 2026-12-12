// The build's check that dist/ stands alone (scripts/distCheck.mjs): an import that leaves dist/,
// one whose file is missing, one without its `.js` and a bare import of an undeclared package are
// each a problem; a self-contained dist/ (a binding emitted beside it, a `node:` built-in) has none.

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { distProblems } from "../scripts/distCheck.mjs";

let dist = "";
afterEach(() => { rmSync(dist, { recursive: true, force: true }); });

function fixture(files: Record<string, string>): string {
  dist = mkdtempSync(join(tmpdir(), "papote-dist-"));
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dist, name)), { recursive: true });
    writeFileSync(join(dist, name), text);
  }
  return dist;
}

describe("distProblems", () => {
  it("finds nothing in a dist/ that stands alone", () => {
    const d = fixture({
      "packages/plugin/src/contract.d.ts": 'export type { Tone } from "../../../bindings/Tone.js";\nexport type { X } from "./x.js";\n',
      "packages/plugin/src/x.d.ts": 'import type { Y } from "../../../bindings/serde_json/Y.js";\nexport type X = Y | import("./z.js").Z;\n',
      "packages/plugin/src/z.d.ts": "export type Z = 1;\n",
      "packages/plugin/src/backend/index.js": 'import { readFile } from "node:fs";\nexport const words = "a string that says from \\", \\" is fine";\n',
      "bindings/Tone.d.ts": "export type Tone = string;\n",
      "bindings/serde_json/Y.d.ts": 'import type { Tone } from "../Tone.js";\nexport type Y = Tone;\n',
    });
    expect(distProblems(d, ["@papote/plugin"])).toEqual([]);
  });

  it("names each import that leaves dist/, is missing, lacks its .js or is undeclared", () => {
    const d = fixture({
      "packages/plugin/src/index.d.ts": [
        'export type { Tone } from "../../../../bindings/Tone.js";',
        'export type { Gone } from "../../../bindings/Gone.js";',
        'export type { Bare } from "./bare";',
        'import type { JSX } from "solid-js";',
        'export * from "@papote/plugin/view";',
      ].join("\n"),
      "packages/plugin/src/bare.d.ts": "export type Bare = 1;\n",
    });
    const problems = distProblems(d, ["@papote/plugin"]);
    expect(problems).toEqual([
      expect.stringContaining("../../../../bindings/Tone.js, outside dist/"),
      expect.stringContaining("../../../bindings/Gone.js, which is not in dist/"),
      expect.stringContaining("./bare without its .js"),
      expect.stringContaining("solid-js, which the package does not declare"),
    ]);
  });
});
