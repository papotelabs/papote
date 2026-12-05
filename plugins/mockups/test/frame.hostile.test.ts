// A mockup is text an agent (or a person's repository) wrote, drawn in every Markdown document: the
// format reader, the HTML the `ui` kind becomes, the Markdown subset and the CSS rewriting run on
// it. These are what a hostile mockup would try: markup in every text, prototype names for props,
// deep and wide trees, text built to make a regular expression slow, and odd CSS.

import { describe, expect, it } from "vitest";
import {
  MAX_SOURCE,
  MAX_UI_DEPTH,
  MAX_UI_NODES,
  UI_TAGS,
  detectKind,
  fenceOf,
  htmlSize,
  kindOfLang,
  parseUi,
  type UiElement,
} from "../shared/format.ts";
import { mediaMatches, rewriteSelector } from "../frame/css.ts";
import { themeOf } from "../frame/theme.ts";
import { escapeHtml, miniMarkdown, uiHtml } from "../frame/uiHtml.ts";

const theme = themeOf({ dark: false, accent: "#123456" });
const at = { width: 800, height: 600, dark: false };

function render(tree: unknown): string {
  const read = parseUi(JSON.stringify(tree));
  if (!read.ok) throw new Error(read.message);
  return uiHtml(read.value.root, theme);
}

const within = (limitMs: number, work: () => void) => {
  const started = performance.now();
  work();
  expect(performance.now() - started).toBeLessThan(limitMs);
};

const MARKUP = `<img src=x onerror=alert(1)>"'><script>alert(1)</script>`;
const PROTOTYPE_NAMES = ["constructor", "__proto__", "toString", "hasOwnProperty", "valueOf"];

const DRAWN_TAGS = new Set(["div", "span", "code", "p", "ul", "li", "b", "i", "table", "thead", "tbody", "tr", "th", "td"]);
const DRAWN_ATTRIBUTES = new Set(["class", "style", "title", "aria-hidden"]);

/**
 * Whether the HTML holds a tag or an attribute the drawing does not make: every `<` must open one
 * of the tags above, with only the attributes above, each value in double quotes with no quote in it.
 */
function hasLiveMarkup(html: string): boolean {
  const tag = /<\/?([a-z0-9]+)((?:\s+[a-z-]+="[^"<>]*")*)\s*>/g;
  let known = 0;
  for (const m of html.matchAll(tag)) {
    known++;
    if (!DRAWN_TAGS.has(m[1] ?? "")) return true;
    for (const attribute of (m[2] ?? "").matchAll(/\s([a-z-]+)="[^"]*"/g)) if (!DRAWN_ATTRIBUTES.has(attribute[1] ?? "")) return true;
  }
  return known !== (html.match(/</g) ?? []).length;
}

describe("every piece of a mockup's text is escaped in the HTML", () => {
  const textProps: [string, string][] = [
    ["ui-button", "label"],
    ["ui-chip", "label"],
    ["ui-icon-button", "label"],
    ["ui-text-field", "label"],
    ["ui-text-field", "placeholder"],
    ["ui-text-field", "value"],
    ["ui-text-field", "keyHint"],
    ["ui-text-area", "placeholder"],
    ["ui-text-area", "value"],
    ["ui-spinner", "label"],
    ["ui-checkbox", "label"],
    ["ui-checkbox", "detail"],
    ["ui-checkbox", "badge"],
    ["ui-switch", "label"],
    ["ui-tab", "label"],
    ["ui-rail-item", "label"],
    ["ui-rail-item", "badge"],
    ["ui-empty", "title"],
    ["ui-empty", "text"],
    ["ui-avatar", "name"],
  ];

  it.each(textProps)("%s %s", (tag, prop) => {
    const wrap: Record<string, unknown> = { "ui-tab": "ui-tabs", "ui-rail-item": "ui-rail" };
    const node = { tag, props: { [prop]: MARKUP, icon: MARKUP, label: prop === "label" ? MARKUP : "ok" } };
    const outer = wrap[tag];
    const tree = outer ? { tag: outer, children: [node] } : node;
    const html = render(tree);
    expect(hasLiveMarkup(html), html).toBe(false);
  });

  it("escapes text children, option labels and table cells and headings", () => {
    const html = render({
      tag: "ui-stack",
      children: [
        MARKUP,
        { tag: "ui-text", children: [MARKUP] },
        { tag: "ui-segmented", props: { options: [{ value: MARKUP, label: MARKUP }], value: MARKUP } },
        { tag: "ui-select", props: { options: [{ value: "a", label: MARKUP }], value: "a" } },
        { tag: "ui-radio-group", props: { options: [{ value: "a", label: MARKUP, detail: MARKUP, badge: MARKUP }] } },
        { tag: "ui-table", props: { columns: [{ label: MARKUP, align: "end" }] }, children: [{ tag: "ui-table-row", children: [MARKUP] }] },
        { tag: "ui-markdown", props: { text: `# ${MARKUP}\n\n- ${MARKUP}\n\n[${MARKUP}](${MARKUP})` } },
      ],
    });
    expect(hasLiveMarkup(html), html).toBe(false);
  });

  it("escapes a quote that would end an attribute", () => {
    const html = render({ tag: "ui-icon-button", props: { label: `" onmouseover="alert(1)` } });
    expect(html).toContain("&quot; onmouseover=&quot;alert(1)");
    expect(hasLiveMarkup(html), html).toBe(false);
  });

  it("escapes ampersands once, so an entity in the text is shown, not decoded", () => {
    expect(escapeHtml("&lt;&amp;")).toBe("&amp;lt;&amp;amp;");
    expect(escapeHtml("")).toBe("");
    expect(escapeHtml(MARKUP)).not.toMatch(/[<>"]/);
  });

  it("does not let a prop put a style or a class of its own on an element", () => {
    const html = render({ tag: "ui-stack", props: { style: "background:url(http://x)", class: "x", onClick: "x", id: "i" }, children: [] });
    expect(html).not.toMatch(/http|onClick|class="x"|id="i"/);
  });

  it("does not take a number's text for markup, nor an object's for text", () => {
    const html = render({ tag: "ui-stack", children: [7, { tag: "ui-text", children: [3.5, "x"] }] });
    expect(html).toContain("7");
    expect(html).not.toContain("[object");
  });
});

describe("a prop that is a name on Object's prototype is a plain value", () => {
  it.each(PROTOTYPE_NAMES)("%s as align, justify, icon and size", (name) => {
    const html = render({
      tag: "ui-stack",
      props: { align: name },
      children: [
        { tag: "ui-row", props: { align: name, justify: name }, children: [{ tag: "ui-button", props: { icon: name, size: name, tone: name } }] },
        { tag: "ui-icon-button", props: { icon: name } },
        { tag: "ui-badge", props: { icon: name, tone: name } },
        { tag: "ui-avatar", props: { size: name, shape: name, name } },
      ],
    });
    expect(html).not.toMatch(/function|\[object|undefined|NaN/);
    expect(html).not.toContain("align-items:" + name);
  });

  it.each(PROTOTYPE_NAMES)("refuses %s as a tag, with or without the ui- prefix", (name) => {
    for (const tag of [name, `ui-${name}`]) {
      const read = parseUi(JSON.stringify({ tag }));
      expect(read.ok, tag).toBe(false);
    }
  });

  it.each(PROTOTYPE_NAMES)("keeps %s as an option value and a column label", (name) => {
    const html = render({
      tag: "ui-segmented",
      props: { options: [{ value: name, label: name }], value: name },
    });
    expect(html).toContain(name);
  });
});

describe("numbers of any kind do not break the HTML", () => {
  it("clamps a gap, a level, rows, columns, a share and a value to what the look has", () => {
    const html = render({
      tag: "ui-stack",
      props: { gap: 1e9, pad: -3 },
      children: [
        { tag: "ui-heading", props: { level: 1e9 } },
        { tag: "ui-text-area", props: { rows: 1e9 } },
        { tag: "ui-grid", props: { columns: 1e9, gap: -1 }, children: [{ tag: "ui-grid-cell", props: { column: -5, columns: 1e12, row: 1e12, rows: -1 } }] },
        { tag: "ui-splitter", props: { value: 1e9 }, children: ["a", "b"] },
        { tag: "ui-progress", props: { value: 1e9, max: -4 } },
        { tag: "ui-progress", props: { value: -1e9, max: 0 } },
      ],
    });
    expect(html).not.toMatch(/NaN|Infinity|e\+\d/);
    expect(html).toContain("repeat(12,");
    expect(html).toContain("flex:0 0 90%");
  });

  it("takes NaN and Infinity from JSON as dropped props, since JSON has none", () => {
    const read = parseUi('{"tag":"ui-progress","props":{"value":1e999,"max":-1e999}}');
    expect(read.ok).toBe(true);
    if (read.ok) expect(read.value.root.props.value).toBeUndefined();
  });
});

describe("the reader refuses a tree built to be too big", () => {
  const nest = (depth: number): unknown => {
    let node: unknown = { tag: "ui-text", children: ["leaf"] };
    for (let i = 0; i < depth; i++) node = { tag: "ui-stack", children: [node] };
    return node;
  };

  it("stops at the depth limit, and at a depth that overflows JSON.parse itself", () => {
    expect(parseUi(JSON.stringify(nest(MAX_UI_DEPTH - 2))).ok).toBe(true);
    const deep = parseUi(JSON.stringify(nest(MAX_UI_DEPTH + 5)));
    expect(deep.ok).toBe(false);
    if (!deep.ok) expect(deep.message).toContain("deeper");
    const extreme = parseUi("[".repeat(100_000));
    expect(extreme.ok).toBe(false);
    const nested = parseUi(`{"tag":"ui-stack","children":[`.repeat(20_000));
    expect(nested.ok).toBe(false);
  });

  it("stops at the node limit", () => {
    const children = Array.from({ length: MAX_UI_NODES + 1 }, () => ({ tag: "ui-text" }));
    const read = parseUi(JSON.stringify({ tag: "ui-stack", children }));
    expect(read.ok).toBe(false);
    if (!read.ok) expect(read.message).toContain("more than");
  });

  it("refuses a source over the size limit before parsing it", () => {
    const read = parseUi(" ".repeat(MAX_SOURCE + 1));
    expect(read.ok).toBe(false);
    within(200, () => parseUi("x".repeat(5_000_000)));
  });

  it("keeps a very long text prop to a bounded length", () => {
    const read = parseUi(JSON.stringify({ tag: "ui-text-field", props: { value: "x".repeat(90_000), label: "y".repeat(90_000) } }));
    expect(read.ok).toBe(true);
    if (read.ok) expect(String(read.value.root.props.value).length).toBeLessThanOrEqual(20_000);
  });

  it("caps the options and columns lists", () => {
    const options = Array.from({ length: 5000 }, (_, i) => ({ value: `v${i}`, label: `l${i}` }));
    const columns = Array.from({ length: 500 }, (_, i) => `c${i}`);
    const read = parseUi(JSON.stringify({ tag: "ui-stack", children: [{ tag: "ui-select", props: { options } }, { tag: "ui-table", props: { columns } }] }));
    expect(read.ok).toBe(true);
    if (!read.ok) return;
    const [select, table] = read.value.root.children as UiElement[];
    expect(select?.props.options as unknown[]).toHaveLength(200);
    expect(table?.props.columns as unknown[]).toHaveLength(64);
  });

  it("refuses the shapes that are not a tree", () => {
    for (const source of ["null", "7", '"x"', "[]", "[1]", '{"root":null}', '{"root":"text"}', '{"root":7}', '{"tag":7}', "{", ""]) {
      expect(parseUi(source).ok, source).toBe(false);
    }
  });

  it("does not run an own `__proto__` key in props or a node through the prototype", () => {
    const read = parseUi('{"tag":"ui-stack","props":{"__proto__":{"gap":3},"gap":1},"children":[]}');
    expect(read.ok).toBe(true);
    expect(({} as Record<string, unknown>).gap).toBeUndefined();
    if (read.ok) expect(read.value.root.props.gap).toBe(1);
  });
});

describe("the kind and the fence of a text of any shape", () => {
  it("tells a kind from odd text without throwing", () => {
    for (const text of ["", " ", "\u0000", "\u202E<", "<".repeat(10), "{".repeat(100_000), "[".repeat(100_000), "{\"a\":", "﻿{}"]) {
      expect(["ui", "html", "wireframe"]).toContain(detectKind(text));
    }
    expect(detectKind("\n  <p>x</p>")).toBe("html");
    expect(detectKind("{}")).toBe("ui");
    expect(detectKind("{ Salt }")).toBe("wireframe");
  });

  it("knows only the fence languages it names", () => {
    for (const lang of ["", "mockup", "MOCKUP-UI", "mockup-ui ", "mockup-ui\u0000", "__proto__", "constructor", "mockup-svg"]) {
      expect(kindOfLang(lang), lang).toBeNull();
    }
    expect(kindOfLang("mockup-html")).toBe("html");
  });

  it("makes a fence longer than any run of backticks, so a source cannot close it", () => {
    for (const source of ["```", "````\n```\n", "`".repeat(1000), "a`b``c```d", "```mockup-ui\n{}\n```\n"]) {
      const fenced = fenceOf("html", source);
      const fence = /^`+/.exec(fenced)?.[0] ?? "";
      const longest = Math.max(0, ...[...source.matchAll(/`+/g)].map((m) => m[0].length));
      expect(fence.length).toBeGreaterThan(longest);
      expect(fenced.endsWith(fence)).toBe(true);
    }
  });

  it("fences a source with a hundred thousand runs of backticks", () => {
    const source = "`a".repeat(100_000);
    within(1000, () => expect(fenceOf("ui", source).startsWith("```")).toBe(true));
  });
});

describe("htmlSize reads the size a page asks for", () => {
  it.each([
    ['<meta name="mockup-size" content="390x844">', { width: 390, minHeight: 844 }],
    ["<meta name=mockup-size content=1280>", { width: 1280, minHeight: 0 }],
    ['<meta content="500x99999" name="mockup-size">', { width: 500, minHeight: 8000 }],
    ['<meta name="mockup-size" content="99999">', { width: 2400, minHeight: 0 }],
    ['<meta name="mockup-size" content="1">', { width: 1024, minHeight: 0 }],
    ['<meta name="viewport" content="width=500">', { width: 1024, minHeight: 0 }],
    ["", { width: 1024, minHeight: 0 }],
  ])("%j", (source, size) => {
    expect(htmlSize(source)).toEqual(size);
  });

  it("answers in good time to a text built to make the pattern backtrack", () => {
    within(500, () => {
      htmlSize(`<meta ${"name ".repeat(50_000)}`);
      htmlSize(`<meta ${"x".repeat(200_000)}`);
      htmlSize("<meta ".repeat(30_000));
      htmlSize(`<meta name="mockup-size" content="${" ".repeat(150_000)}`);
    });
  });

  it("reads the first meta that names the size, not a later or hidden one", () => {
    expect(htmlSize('<meta name="mockup-size" content="300x400"><meta name="mockup-size" content="900x900">')).toEqual({ width: 300, minHeight: 400 });
  });
});

describe("the Markdown subset", () => {
  it("never lets a heading, list or link through as live markup", () => {
    const html = miniMarkdown(`# ${MARKUP}\n\n- ${MARKUP}\n\n${MARKUP}\n\n[x](javascript:alert(1))\n\n[${MARKUP}](x)`);
    expect(hasLiveMarkup(html), html).toBe(false);
    expect(html).not.toMatch(/href|javascript/i);
  });

  it("takes text built to make its patterns slow in good time", () => {
    const hostile = [
      "[".repeat(200_000),
      "[a".repeat(100_000),
      "[a](".repeat(50_000),
      "`".repeat(200_000),
      "*".repeat(200_000),
      "**a".repeat(60_000),
      "- " + " ".repeat(200_000) + "\r",
      "#" + " ".repeat(200_000) + "\r",
      "\n".repeat(200_000),
      "  ".repeat(100_000) + "x",
      " ".repeat(100_000) + "-" + " ".repeat(100_000),
    ];
    for (const text of hostile) within(1500, () => miniMarkdown(text));
  });

  it("reads lists, headings and blank lines at their edges", () => {
    expect(miniMarkdown("")).toBe('<div class="p-md"></div>');
    expect(miniMarkdown("-")).toBe('<div class="p-md"><p>-</p></div>');
    expect(miniMarkdown("- ")).toContain("<ul><li></li></ul>");
    expect(miniMarkdown("#")).toContain("<p>#</p>");
    expect(miniMarkdown("####### seven")).toContain("<p>####### seven</p>");
    expect(miniMarkdown("# One\n- a\n- b\ntext")).toBe('<div class="p-md"><div class="p-h p-h2">One</div><ul><li>a</li><li>b</li></ul><p>text</p></div>');
  });

  it("keeps a link's text and drops its target", () => {
    expect(miniMarkdown("[a](b) and [c d](e f)")).toContain('<span class="p-link">a</span> and <span class="p-link">c d</span>');
  });
});

describe("rewriteSelector and mediaMatches take any CSS text", () => {
  it("points html, body and :root at the wrappers, and only where they are the element", () => {
    expect(rewriteSelector("html, body")).toBe(".mk-html, .mk-body");
    expect(rewriteSelector(":root")).toBe(".mk-html");
    expect(rewriteSelector("body > p")).toBe(".mk-body > p");
    expect(rewriteSelector(".body, #html, a.html, htmlx, xbody, [data-html]")).toBe(".body, #html, a.html, htmlx, xbody, [data-html]");
    expect(rewriteSelector("")).toBe("");
  });

  it("takes a selector built to make its patterns slow in good time", () => {
    for (const selector of [" ".repeat(200_000) + "html", "html".repeat(50_000), ",".repeat(200_000), "(".repeat(100_000) + "body", ":root".repeat(40_000)]) {
      within(1500, () => rewriteSelector(selector));
    }
  });

  it("decides a media query of any shape without throwing", () => {
    for (const query of ["", " ", ",", ",,,", "not", "only", "and", "(", ")", "()", "(min-width", "(min-width:)", "(min-width: abc)", "(width >=)", "(width >= 1e999px)", "not not screen", "\u0000", MARKUP]) {
      expect(typeof mediaMatches(query, at)).toBe("boolean");
    }
  });

  it("decides the plain queries the way a browser does", () => {
    expect(mediaMatches("", at)).toBe(true);
    expect(mediaMatches("screen and (min-width: 600px)", at)).toBe(true);
    expect(mediaMatches("screen and (min-width: 900px)", at)).toBe(false);
    expect(mediaMatches("print", at)).toBe(false);
    expect(mediaMatches("not print", at)).toBe(true);
    expect(mediaMatches("(width >= 700px) and (width < 900px)", at)).toBe(true);
    expect(mediaMatches("(max-width: 40em)", at)).toBe(false);
    expect(mediaMatches("(min-width: 50em), print", at)).toBe(true);
    expect(mediaMatches("(prefers-color-scheme: dark)", at)).toBe(false);
    expect(mediaMatches("(constructor)", at)).toBe(false);
    expect(mediaMatches("(__proto__: x)", at)).toBe(false);
  });

  it("takes a media query built to make its patterns slow in good time", () => {
    for (const query of [" ".repeat(200_000) + "and" + " ".repeat(200_000), "(min-width:" + " ".repeat(200_000) + ")", "(width >=" + " ".repeat(200_000) + ")", "1".repeat(200_000), "a and ".repeat(50_000)]) {
      within(1500, () => mediaMatches(query, at));
    }
  });

  it("knows every component it draws", () => {
    // A tag the reader accepts is a tag the writer draws: no `undefined` renderer.
    for (const tag of UI_TAGS) {
      const wrap: Record<string, string> = { "ui-tab": "ui-tabs", "ui-rail-item": "ui-rail", "ui-table-row": "ui-table", "ui-grid-cell": "ui-grid" };
      const node = { tag };
      const html = render(wrap[tag] ? { tag: wrap[tag], children: [node] } : node);
      expect(typeof html).toBe("string");
    }
  });
});
