// The Salt wireframe drawn as SVG (frame/saltSvg.ts), the theme check (frame/draw.ts), and the
// parser kept as it was in the shell. Mermaid is drawn in the app, in the frame.

import { describe, expect, it } from "vitest";
import { parseSalt } from "../frame/salt.ts";
import { escapeXml, saltSvg, textWidth } from "../frame/saltSvg.ts";
import { themeOf } from "../frame/theme.ts";

const theme = themeOf({ dark: false });

function svgOf(source: string): string {
  const parsed = parseSalt(source);
  if (!parsed.ok) throw new Error(parsed.message);
  return saltSvg(parsed.root, theme);
}

describe("saltSvg", () => {
  it("draws each widget", () => {
    const svg = svgOf('{+\n[Save] | "name" | ^Logs^\n[X] keep | ( ) other\n--\n}');
    expect(svg.startsWith("<svg ")).toBe(true);
    expect(svg).toMatch(/viewBox="0 0 \d+ \d+"/);
    expect(svg).toContain(">Save</text>");
    expect(svg).toContain(">name</text>");
    expect(svg).toContain(">Logs</text>");
    expect(svg).toContain(">keep</text>");
    expect(svg).toContain("<circle");
    expect(svg).toContain("<line");
    expect(svg).toContain('aria-label="Wireframe"');
  });

  it("lines up columns: a wider cell widens its whole column", () => {
    const narrow = svgOf("{\nA | B\nC | D\n}");
    const wide = svgOf("{\nA | B\nA very long first cell | D\n}");
    const width = (s: string) => Number(/viewBox="0 0 (\d+)/.exec(s)?.[1]);
    expect(width(wide)).toBeGreaterThan(width(narrow) + textWidth("A very long first cell") - textWidth("C") - 1);
  });

  it("escapes every text, so a block cannot write markup", () => {
    const svg = svgOf('{\n<script>alert(1)</script> | "a&b" | [<img onerror=x>]\n}');
    expect(svg).not.toContain("<script");
    expect(svg).not.toContain("<img");
    expect(svg).toContain("&lt;script&gt;");
    expect(svg).toContain("a&amp;b");
    expect(escapeXml(`"'<>&`)).toBe("&quot;&#39;&lt;&gt;&amp;");
  });

  it("draws nested and lined groups", () => {
    const svg = svgOf("{#\nName | {+ [OK] | [Cancel] }\n}");
    expect(svg.match(/<rect /g)?.length).toBeGreaterThanOrEqual(3);
    expect(svg).toContain(">Cancel</text>");
  });
});

describe("themeOf", () => {
  it("keeps the shell's colours and refuses anything that is not a colour or a font", () => {
    const t = themeOf({ dark: true, text: "#fff", accent: 'red" onload="x', font: "url(http://x)" , surface: 12 });
    expect(t.dark).toBe(true);
    expect(t.text).toBe("#fff");
    expect(t.accent).toBe("#e4dbf0");
    expect(t.font).toBe("system-ui, sans-serif");
    expect(t.surface).toBe("#211f1c");
    expect(themeOf(undefined).surface).toBe("#ffffff");
  });
});
