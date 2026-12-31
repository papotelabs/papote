// Every icon name the shell's own code names as a literal is drawn by the library (ui/lib/Icon.tsx),
// not its placeholder square: a conversation's Compact and Learn showed the placeholder, as `shrink`
// and `graduation-cap` were named in ui/dock and drawn nowhere.
//
// What it reads, in src/**/*.ts(x): an `icon=` attribute (`icon="plus"`, `icon={busy ? "x" : "check"}`),
// the `name=` of an `<Icon>`, `<Glyph>` or `<LucideIcon>`, and an `icon:` property (a menu item's).
// Not found: a name computed at run time or held in a constant, and one a plugin sends
// (test/pluginIconsUsed.test.ts reads those).

import { describe, expect, it } from "vitest";
import { iconFor } from "../src/ui/lib/Icon";
import { LUCIDE_NAME, literals, stripComments } from "./iconUses";

const placeholder = iconFor("no-such-icon");

const SOURCES = import.meta.glob<string>(["../src/**/*.ts", "../src/**/*.tsx", "!../src/**/*.d.ts"], { eager: true, query: "?raw", import: "default" });

/** A quoted value, or the literals of a braced one (`{busy ? "x" : "check"}`); none for an element or a variable. */
const VALUE = String.raw`(?:"([^"]*)"|\{([^{}<]*)\})`;
const ATTRIBUTE = new RegExp(String.raw`\bicon=${VALUE}`, "g");
const COMPONENT = new RegExp(String.raw`<(?:Icon|Glyph|LucideIcon)\b[^<>]*?\bname=${VALUE}`, "g");
/** `icon: …` as a property (the key follows `{` or `,`), up to the entry's end. */
const PROPERTY = /(?<=[{,]\s*)icon:([^,;{}]*)/g;

/** The icon names a shell source names as literals (see the file's head for the forms read). */
function shellIcons(source: string): string[] {
  const code = stripComments(source);
  const out: string[] = [];
  for (const m of [...code.matchAll(ATTRIBUTE), ...code.matchAll(COMPONENT)]) out.push(...(m[1] === undefined ? literals(m[2] ?? "") : [m[1]]));
  for (const m of code.matchAll(PROPERTY)) out.push(...literals(m[1] ?? ""));
  return out.filter((name) => name !== "");
}

describe("shellIcons", () => {
  it("reads icon=, an icon component's name= and an icon: property, a ternary's both sides, and no other name", () => {
    const code = [
      "// <Glyph name=\"in-a-comment\" />",
      "<MenuItem icon=\"shrink\" label={t(\"compact\")} />",
      "<IconButton icon={busy() ? \"loader\" : \"check\"} label=\"Go\" />",
      "<CardTitle icon={<Glyph name=\"graduation-cap\" />} kind=\"lessons\" />",
      "<Icon class=\"x\"\n  name={open() ? \"chevron-down\" : \"chevron-right\"} />",
      "<input name=\"email\" /><Chip icon={own.icon} />",
      "items.push({ id: \"learn\", label: t(\"learn\"), icon: \"sparkles\", run });",
      "const row = { icon: entry.pane.icon ?? \"panel-left\", label: \"icon: nope\" };",
      "interface Item { label: string; icon: string }",
    ].join("\n");
    expect(shellIcons(code).sort()).toEqual(["check", "chevron-down", "chevron-right", "graduation-cap", "loader", "panel-left", "shrink", "sparkles"]);
  });
});

describe("the icons the shell's own code names", () => {
  const uses = Object.entries(SOURCES).flatMap(([file, text]) =>
    shellIcons(text).filter((name) => LUCIDE_NAME.test(name)).map((name) => ({ name, file: file.replace(/^\.\.\//, "") })));

  it("finds the uses it should (the scan itself works)", () => {
    const names = new Set(uses.map((u) => u.name));
    // An attribute, a Glyph's name, a menu item's `icon:` property, a fallback after `??`.
    for (const name of ["arrow-up", "chevron-right", "shrink", "graduation-cap", "panel-left"]) expect(names.has(name), name).toBe(true);
    expect(uses.length).toBeGreaterThan(200);
  });

  it("are each drawn, not the placeholder", () => {
    const missing = uses.filter((u) => iconFor(u.name) === placeholder).map((u) => `${u.name} (${u.file})`);
    expect([...new Set(missing)].sort()).toEqual([]);
  });

  it.each(["shrink", "graduation-cap", "panel-left", "panel-right", "hash", "external-link", "circle-check", "circle-stop"])("%s is drawn", (name) => {
    expect(iconFor(name)).not.toBe(placeholder);
  });
});
