// The frame's pure parts: the answer for each kind, the theme and the CSS rewriting. The HTML
// kind's picture (frame/picture.ts) lays a page out, which needs a browser: it is checked in the app.

import { describe, expect, it } from "vitest";
import { mediaMatches, rewriteSelector } from "../frame/css.ts";
import { draw } from "../frame/draw.ts";
import { themeOf } from "../frame/theme.ts";

describe("the answer for each kind", () => {
  it("answers a ui block as its tree, with its width, for the shell to draw", async () => {
    const source = JSON.stringify({
      width: 640,
      root: { tag: "ui-row", props: { gap: 2, justify: "between" }, children: [{ tag: "ui-button", props: { tone: "primary", icon: "plus" }, children: ["Add"] }] },
    });
    const answer = JSON.parse(await draw({ lang: "mockup-ui", source })) as { papoteUi: number; width: number; root: { tag: string; props: Record<string, unknown>; children: { tag: string }[] } };
    expect(answer.papoteUi).toBe(1);
    expect(answer.width).toBe(640);
    expect(answer.root.tag).toBe("ui-row");
    expect(answer.root.props).toEqual({ gap: 2, justify: "between" });
    expect(answer.root.children[0]?.tag).toBe("ui-button");
  });

  it("tells a block of no language from its text", async () => {
    const answer = JSON.parse(await draw({ lang: "mockup", source: '{"tag":"ui-text","children":["hi"]}' })) as { papoteUi: number };
    expect(answer.papoteUi).toBe(1);
  });

  it("draws a wireframe itself, as SVG, with no other plugin in the workspace", async () => {
    const source = "@startsalt\n{\n[OK]\n}\n@endsalt";
    const svg = await draw({ lang: "mockup-wireframe", source });
    expect(svg.startsWith("<svg")).toBe(true);
    expect(svg).toContain(">OK<");
    expect(svg).not.toContain("papoteFence");
    // A block of no language that is Salt is a wireframe too.
    expect((await draw({ lang: "mockup", source: "{\n  Name | \"Ada\"\n}" })).startsWith("<svg")).toBe(true);
  });

  it("says why a wireframe cannot be read", async () => {
    await expect(draw({ lang: "mockup-wireframe", source: `{\n${"x".repeat(20_001)}\n}` })).rejects.toThrow("too long");
  });

  it("says why a tree cannot be read", async () => {
    await expect(draw({ lang: "mockup-ui", source: '{"tag":"ui-nonsense"}' })).rejects.toThrow();
  });
});

describe("the theme", () => {
  it("refuses values that could carry markup or a link", () => {
    const t = themeOf({ text: "url(x)", surface: "<b>", accent: "red" });
    expect(t.text).not.toContain("url");
    expect(t.surface).not.toContain("<");
    expect(t.accent).toBe("red");
    expect(themeOf({ dark: true }).dark).toBe(true);
  });
});

describe("an HTML mockup's style sheets", () => {
  it("point html, body and :root at the wrappers", () => {
    expect(rewriteSelector("body")).toBe(".mk-body");
    expect(rewriteSelector("html body > .a, :root")).toBe(".mk-html .mk-body > .a, .mk-html");
    expect(rewriteSelector("body.dark p")).toBe(".mk-body.dark p");
    expect(rewriteSelector(".body, #html, tbody")).toBe(".body, #html, tbody");
  });

  it("decide media queries for the mockup's width and the app's theme", () => {
    const phone = { width: 390, height: 844, dark: false };
    expect(mediaMatches("(max-width: 600px)", phone)).toBe(true);
    expect(mediaMatches("screen and (min-width: 40em)", phone)).toBe(false);
    expect(mediaMatches("print", phone)).toBe(false);
    expect(mediaMatches("not print", phone)).toBe(true);
    expect(mediaMatches("(prefers-color-scheme: dark)", { ...phone, dark: true })).toBe(true);
    expect(mediaMatches("(width >= 768px)", phone)).toBe(false);
    expect(mediaMatches("(orientation: portrait), print", phone)).toBe(true);
    expect(mediaMatches("(unknown-feature)", phone)).toBe(false);
  });
});
