// The frame's pure parts: the `ui` kind's HTML, the theme and the CSS rewriting. The picture itself
// (frame/picture.ts) lays a page out, which needs a browser: it is checked in the app.

import { describe, expect, it } from "vitest";
import { parseUi } from "../shared/format.ts";
import { mediaMatches, rewriteSelector } from "../frame/css.ts";
import { themeOf } from "../frame/theme.ts";
import { escapeHtml, miniMarkdown, uiCss, uiHtml } from "../frame/uiHtml.ts";

const theme = themeOf({ dark: false, accent: "#123456" });

function html(tree: unknown): string {
  const read = parseUi(JSON.stringify(tree));
  if (!read.ok) throw new Error(read.message);
  return uiHtml(read.value.root, theme);
}

describe("the ui kind as HTML", () => {
  it("escapes every piece of the mockup's text", () => {
    const out = html({ tag: "ui-stack", children: ["<script>x</script>", { tag: "ui-button", props: { label: '"><img>' } }, { tag: "ui-text-field", props: { placeholder: "<b>" } }] });
    expect(out).not.toMatch(/<script|<img|<b>/);
    expect(out).toContain("&lt;script&gt;");
    expect(escapeHtml(`a&<>"`)).toBe("a&amp;&lt;&gt;&quot;");
  });

  it("draws layout, spacing and tones as Papote does", () => {
    const out = html({ tag: "ui-row", props: { gap: 2, justify: "between", pad: 3 }, children: [{ tag: "ui-button", props: { tone: "primary", icon: "plus" }, children: ["Add"] }] });
    expect(out).toContain('class="p-row" style="gap:8px;padding:12px 12px;align-items:center;justify-content:space-between;"');
    expect(out).toContain('class="p-btn t-primary"');
    expect(out).toContain(">+</span>Add");
  });

  it("draws fields, choices, tabs and tables with their state", () => {
    const out = html({
      tag: "ui-stack",
      children: [
        { tag: "ui-text-field", props: { label: "Email", value: "a@b.c" } },
        { tag: "ui-select", props: { label: "Role", options: ["Reader", "Editor"], value: "Editor" } },
        { tag: "ui-checkbox", props: { label: "Keep", checked: true } },
        { tag: "ui-switch", props: { label: "On" } },
        { tag: "ui-tabs", children: [{ tag: "ui-tab", props: { label: "One", current: true } }, { tag: "ui-tab", props: { label: "Two" } }] },
        { tag: "ui-table", props: { columns: ["Name", { label: "Size", align: "end" }] }, children: [{ tag: "ui-table-row", children: ["a.txt", "3 KB"] }] },
        { tag: "ui-progress", props: { value: 25 } },
      ],
    });
    expect(out).toContain('<div class="p-label">Email</div>');
    expect(out).toContain(">a@b.c<");
    expect(out).toContain("Editor</span><span class=\"p-caret\">");
    expect(out).toContain('p-check p-on">✓');
    expect(out).toContain('class="p-switch"');
    expect(out).toContain('class="p-tab p-on"');
    expect(out).toContain('<th class="p-end">Size</th>');
    expect(out).toContain('<td class="p-end">3 KB</td>');
    expect(out).toContain("width:25%");
  });

  it("writes CSS in the theme's colours, never a url", () => {
    const css = uiCss(theme);
    expect(css).toContain("#123456");
    expect(css).not.toMatch(/url\(/);
  });

  it("reads a little Markdown", () => {
    expect(miniMarkdown("# Title\n\nSome **bold** and `code`.\n\n- one\n- two")).toBe(
      '<div class="p-md"><div class="p-h p-h2">Title</div><p>Some <b>bold</b> and <code class="p-code">code</code>.</p><ul><li>one</li><li>two</li></ul></div>',
    );
    expect(miniMarkdown("<i>x</i>")).not.toContain("<i>x");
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
