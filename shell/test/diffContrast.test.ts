// The diff's changed lines (editor/diffLook.ts) keep every syntax colour of the editor
// (editor/theme.ts) at 4.5:1: on the added and removed lines' grounds, and on the changed-word
// patches over them (the tone's ink at `--diff-word`), in the light palette (base.css) and the dark
// one (theme.css). The colours are read from the sources, so a colour or a token changed is checked.

import { describe, expect, it } from "vitest";
import diffLook from "../src/editor/diffLook.ts?raw";
import editorTheme from "../src/editor/theme.ts?raw";
import { contrast, MIN_CONTRAST, type Rgb } from "../src/log/contrast";
import { color, PALETTES } from "./cssTokens";

/** The tokens the syntax colours name, a `var(--a, var(--b))` read as `--a` (`--code-comment`). */
function syntaxTokens(): string[] {
  const block = editorTheme.slice(editorTheme.indexOf("HighlightStyle.define"));
  const names = [...block.matchAll(/color: "var\(--([\w-]+)/g)].map((m) => m[1] ?? "");
  // The editor's own text colour, for what no tag colours.
  return [...new Set(["text", ...names])];
}

/** What a token stands for on a changed line: diffLook's own value of it there, else itself. */
function onChangedLine(name: string): string {
  const own = [...diffLook.matchAll(/"--([\w-]+)": "var\(--([\w-]+)\)"/g)].find((m) => m[1] === name);
  return own?.[2] ?? name;
}

/** `ink` at `share` over `ground`, as the browser composites the patch (sRGB). */
const over = (ink: Rgb, share: number, ground: Rgb): Rgb =>
  ink.map((v, i) => share * v + (1 - share) * (ground[i] ?? 0)) as unknown as Rgb;

describe("the sources read", () => {
  it("name the syntax colours, the comment's on a changed line, and the patch's ink", () => {
    expect(syntaxTokens()).toEqual(expect.arrayContaining(["text", "accent-text", "ok-text", "code-comment", "bad-text", "pending-text", "text-2"]));
    expect(onChangedLine("code-comment")).toBe("text-2");
    expect(diffLook).toMatch(/var\(--\$\{tone\}-text\) var\(--diff-word/);
  });
});

describe.each(PALETTES)("a changed line, %s palette", (_name, vars, fallback) => {
  const share = Number.parseFloat(vars.get("diff-word") ?? fallback?.get("diff-word") ?? "") / 100;
  const tone = (t: "ok" | "bad") => ({ line: color(vars, `${t}-bg`, fallback), ink: color(vars, `${t}-text`, fallback) });
  const grounds: [string, Rgb][] = (["ok", "bad"] as const).flatMap((t): [string, Rgb][] => {
    const { line, ink } = tone(t);
    return [[`--${t}-bg`, line], [`the ${t} patch`, over(ink, share, line)]];
  });
  const pairs = syntaxTokens().flatMap((token) => grounds.map(([ground, rgb]) => [token, ground, rgb] as const));

  it("has a patch share", () => {
    expect(share).toBeGreaterThan(0);
  });

  it.each(pairs)("--%s is readable on %s", (token, _ground, rgb) => {
    expect(contrast(color(vars, onChangedLine(token), fallback), rgb)).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });
});
