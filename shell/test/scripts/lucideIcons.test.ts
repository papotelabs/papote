// scripts/lucide-icons.mjs: lucide-static's nodes made compact and checked, its older names found,
// its tags joined, the SDK's file of names; and the files in the repository are what the pinned
// package gives, so a version bump without a run of `pnpm icons:lucide` fails here.

import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { aliasesOf, compactNodes, generate, namesModule, pascal, tagLine } from "../../scripts/lucide-icons.mjs";

const shell = fileURLToPath(new URL("../..", import.meta.url));
const temps: string[] = [];
afterEach(() => { for (const dir of temps.splice(0)) rmSync(dir, { recursive: true, force: true }); });

/** A checkout's folders under a fresh temporary root: its shell folder. */
function fakeCheckout(): string {
  const root = mkdtempSync(join(tmpdir(), "lucide-gen-"));
  temps.push(root);
  for (const dir of ["shell/src/ui/lib/lucide", "packages/plugin/src", "tools/notices/vendored"]) mkdirSync(join(root, dir), { recursive: true });
  return join(root, "shell");
}

describe("the Lucide generator's parts", () => {
  it("writes a name in Lucide's PascalCase", () => {
    expect(pascal("file-json-2")).toBe("FileJson2");
    expect(pascal("x")).toBe("X");
  });

  it("keeps a path's d alone, any other shape whole, and refuses what is not a shape", () => {
    expect(compactNodes("a", [["path", { d: "M1 1" }], ["circle", { cx: 12, cy: "12", r: "3", key: "k" }]])).toEqual(["M1 1", ["circle", { cx: "12", cy: "12", r: "3" }]]);
    expect(compactNodes("a", [["path", { d: "M1 1", fill: "none" }]])).toEqual([["path", { d: "M1 1", fill: "none" }]]);
    expect(() => compactNodes("a", [])).toThrow(/no drawing/);
    expect(() => compactNodes("a", [["script", {}]])).toThrow(/not a shape/);
    expect(() => compactNodes("a", [["path", { onclick: "x" }]])).toThrow(/not accepted/);
    expect(() => compactNodes("a", ["path"])).toThrow(/not \[tag, attrs\]/);
  });

  it("finds each older name's current one from the ESM entry's export lines", () => {
    const entry = [
      "export { default as Home, default as House } from './icons/house.mjs';",
      "export { default as FileBraces, default as FileJson } from './icons/file-braces.mjs';",
      "export { default as Lost } from './icons/gone.mjs';",
    ].join("\n");
    const current = new Set(["house", "file-braces"]);
    expect(aliasesOf(entry, ["house", "home", "file-json", "lost", "Bad Name"], current)).toEqual({ home: "house", "file-json": "file-braces" });
  });

  it("joins an icon's tags, lowercase and each once", () => {
    expect(tagLine(["Letter", "letter", " font size ", "a,b", 3, ""])).toBe("letter,font size,a b");
    expect(tagLine(undefined)).toBe("");
  });

  it("writes the SDK's names a few to a line", () => {
    const text = namesModule("9.9.9", Array.from({ length: 40 }, (_, i) => `icon-${String(i)}`));
    expect(text).toContain("lucide-static 9.9.9");
    expect(text).toContain('  "icon-0", "icon-1",');
    for (const line of text.split("\n")) expect(line.length).toBeLessThanOrEqual(120);
  });
});

describe("the generated files", () => {
  it("are written from a package's files", () => {
    const pkg = mkdtempSync(join(tmpdir(), "lucide-pkg-"));
    temps.push(pkg);
    mkdirSync(join(pkg, "icons"));
    mkdirSync(join(pkg, "dist", "esm"), { recursive: true });
    writeFileSync(join(pkg, "package.json"), JSON.stringify({ version: "1.0.0" }));
    writeFileSync(join(pkg, "icon-nodes.json"), JSON.stringify({ house: [["path", { d: "M1 1" }]], "Bad Name": [] }));
    writeFileSync(join(pkg, "tags.json"), JSON.stringify({ house: ["Home"] }));
    writeFileSync(join(pkg, "dist", "esm", "lucide-static.mjs"), "export { default as Home, default as House } from './icons/house.mjs';");
    for (const name of ["house", "home"]) writeFileSync(join(pkg, "icons", `${name}.svg`), "<svg/>");
    writeFileSync(join(pkg, "LICENSE"), "ISC License\n");
    const out = fakeCheckout();
    expect(generate(pkg, out)).toEqual({ version: "1.0.0", icons: 1, aliases: 1, tagged: 1 });
    expect(JSON.parse(readFileSync(join(out, "src/ui/lib/lucide/drawings.json"), "utf8"))).toEqual({ version: "1.0.0", icons: { house: ["M1 1"] }, aliases: { home: "house" } });
    expect(JSON.parse(readFileSync(join(out, "src/ui/lib/lucide/tags.json"), "utf8"))).toEqual({ version: "1.0.0", tags: { house: "home" } });
    expect(readFileSync(join(out, "../packages/plugin/src/lucideNames.ts"), "utf8")).toContain('  "house",');
    expect(readFileSync(join(out, "../tools/notices/vendored/lucide-LICENSE.txt"), "utf8")).toBe("ISC License\n");
  });

  it("in the repository are the pinned package's", { timeout: 60_000 }, () => {
    const out = fakeCheckout();
    generate(join(shell, "node_modules", "lucide-static"), out);
    // A checkout with core.autocrlf may hold them with CRLF.
    const text = (file: string) => readFileSync(file, "utf8").replaceAll("\r\n", "\n");
    const same = (made: string, kept: string) => { expect(text(join(out, made)), kept).toBe(text(join(shell, kept))); };
    same("src/ui/lib/lucide/drawings.json", "src/ui/lib/lucide/drawings.json");
    same("src/ui/lib/lucide/tags.json", "src/ui/lib/lucide/tags.json");
    same("../packages/plugin/src/lucideNames.ts", "../packages/plugin/src/lucideNames.ts");
    same("../tools/notices/vendored/lucide-LICENSE.txt", "../tools/notices/vendored/lucide-LICENSE.txt");
  });
});
