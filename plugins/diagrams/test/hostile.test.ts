// Hostile Salt sources and huge input: the parser and the drawing stay fast, bounded and safe.

import { describe, expect, it } from "vitest";
import { MAX_SALT_CELLS, MAX_SALT_SOURCE, parseSalt, saltWidget } from "../frame/salt.ts";
import { escapeXml, saltSvg, textWidth } from "../frame/saltSvg.ts";
import { draw } from "../frame/draw.ts";
import { themeOf } from "../frame/theme.ts";

const theme = themeOf({ dark: false });

/** Runs `f` and fails when it takes over `ms`: the check for super-linear work. */
function within<T>(ms: number, f: () => T): T {
  const t = performance.now();
  const r = f();
  expect(performance.now() - t).toBeLessThan(ms);
  return r;
}

describe("hostile Salt source", () => {
  it("reads a checkbox followed by a long run of spaces in linear time", () => {
    for (const lead of ["[x]", "(x)"]) {
      const text = lead + " ".repeat(19_000) + " ";
      within(500, () => saltWidget(text));
    }
  });

  it("reads many unclosed widget marks in bounded time", () => {
    for (const mark of ["[", "(", '"', "^"]) within(1500, () => parseSalt(mark.repeat(MAX_SALT_SOURCE)));
  });

  it("refuses a source over the limit and an empty one", () => {
    expect(parseSalt("x".repeat(MAX_SALT_SOURCE + 1)).ok).toBe(false);
    expect(parseSalt("").ok).toBe(false);
    expect(parseSalt("\0\0\0").ok).toBe(true);
  });

  it("refuses a deep nest and does not overflow the stack", () => {
    const r = within(500, () => parseSalt("{".repeat(5000)));
    expect(r.ok).toBe(false);
  });

  it("stops at the cell limit", () => {
    const r = within(1500, () => parseSalt("{\n" + "a|".repeat(MAX_SALT_SOURCE / 2 - 4) + "\n}"));
    expect(r.ok).toBe(false);
    expect(MAX_SALT_CELLS).toBeLessThan(MAX_SALT_SOURCE);
  });

  it("refuses stray closing braces", () => {
    expect(parseSalt("}}}").ok).toBe(false);
  });

  it("treats a __proto__ or constructor cell as text", () => {
    for (const word of ["__proto__", "constructor", "toString"]) {
      const r = parseSalt(`{+\n${word} | [${word}]\n}`);
      expect(r.ok).toBe(true);
      expect(Object.keys(Object.prototype)).toHaveLength(0);
    }
  });

  it("copes with CR-only line ends, markup and bidi characters in cells", () => {
    const r = parseSalt('{+\r<script>alert(1)</script> | "\u202Eevil"\r}');
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    const svg = saltSvg(r.root, theme);
    expect(svg).not.toContain("<script>");
    expect(svg).toContain("&lt;script&gt;");
  });

  it("draws the most cells in bounded time", () => {
    const src = "{+\n" + Array.from({ length: 1000 }, () => "[b] | x").join("\n") + "\n}";
    const r = parseSalt(src);
    expect(r.ok).toBe(true);
    if (r.ok) within(2000, () => saltSvg(r.root, theme));
  });
});

describe("hostile text in the drawing", () => {
  it("escapes every XML special in any position", () => {
    expect(escapeXml(`&<>"'`)).toBe("&amp;&lt;&gt;&quot;&#39;");
    expect(escapeXml("__proto__")).toBe("__proto__");
  });

  it("measures huge text without throwing", () => {
    expect(textWidth("宽".repeat(100_000))).toBeGreaterThan(0);
  });
});

describe("draw", () => {
  it("rejects an unknown language and a bad Salt source with a message", async () => {
    await expect(draw({ lang: "__proto__", source: "x" })).rejects.toThrow();
    await expect(draw({ lang: "constructor", source: "x" })).rejects.toThrow();
    await expect(draw({ lang: "salt", source: "}" })).rejects.toThrow();
  });

  it("draws a Salt wireframe whatever theme object it is given", async () => {
    const svg = await draw({ lang: "salt", source: "{+\n[Ok]\n}", theme: { dark: "yes", accent: 5, __proto__: { x: 1 } } as never });
    expect(svg.startsWith("<svg ")).toBe(true);
  });
});
