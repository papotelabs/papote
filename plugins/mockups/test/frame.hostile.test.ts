// A mockup is text an agent (or a person's repository) wrote, drawn in every Markdown document: the
// format reader, the frame's answer and the CSS rewriting run on it. These are what a hostile
// mockup would try: markup in every text, prototype names for props, deep and wide trees, text
// built to make a regular expression slow, and odd CSS. (The shell reads the answer strictly too:
// shell/test/frameAnswer.test.ts.)

import { readFileSync } from "node:fs";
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
import { draw } from "../frame/draw.ts";

/**
 * The shell's `PICTURE_TAGS` (shell/src/ui/lib/diagrams/frameAnswer.ts), read from its text: the
 * shell's modules are not this plugin's to compile, and their imports follow the shell's rules.
 */
const PICTURE_TAGS: ReadonlySet<string> = (() => {
  const shell = readFileSync(new URL("../../../shell/src/ui/lib/diagrams/frameAnswer.ts", import.meta.url), "utf8");
  const list = /PICTURE_TAGS[^=]*=\s*new Set\(\[([^\]]*)\]/.exec(shell)?.[1] ?? "";
  return new Set([...list.matchAll(/"([^"]+)"/g)].map((m) => m[1] ?? ""));
})();

const at = { width: 800, height: 600, dark: false };

const within = (limitMs: number, work: () => void) => {
  const started = performance.now();
  work();
  expect(performance.now() - started).toBeLessThan(limitMs);
};

const MARKUP = `<img src=x onerror=alert(1)>"'><script>alert(1)</script>`;
const PROTOTYPE_NAMES = ["constructor", "__proto__", "toString", "hasOwnProperty", "valueOf"];

describe("what the frame answers for a ui block is data, never markup", () => {
  it("answers the tree as JSON with the markup of its text kept as text", async () => {
    const answer = await draw({ lang: "mockup-ui", source: JSON.stringify({ tag: "ui-stack", children: [MARKUP, { tag: "ui-button", props: { label: MARKUP } }] }) });
    const parsed = JSON.parse(answer) as { papoteUi: number; root: { children: unknown[] } };
    expect(parsed.papoteUi).toBe(1);
    // It is a JSON object: the shell draws each text as a text node, so nothing in it is read as HTML.
    expect(answer.trimStart().startsWith("{")).toBe(true);
    expect(JSON.stringify(parsed.root.children)).toContain("onerror=alert(1)");
  });

  it("draws a wireframe's markup as escaped text, never as markup", async () => {
    const source = `@startsalt\n{\n${MARKUP}\n}\n@endsalt`;
    const svg = await draw({ lang: "mockup-wireframe", source });
    expect(svg.startsWith("<svg")).toBe(true);
    expect(svg).not.toContain("<script");
    expect(svg).not.toContain("<img");
    expect(svg).toContain("&lt;script&gt;");
  });

  it("refuses a tree it cannot read, with the reason", async () => {
    await expect(draw({ lang: "mockup-ui", source: "{" })).rejects.toThrow();
    await expect(draw({ lang: "mockup-ui", source: JSON.stringify({ tag: "constructor" }) })).rejects.toThrow();
  });
});

describe("a prop that is a name on Object's prototype is a plain value", () => {
  it.each(PROTOTYPE_NAMES)("%s as align, justify, icon and size is read as a plain prop", (name) => {
    const read = parseUi(JSON.stringify({
      tag: "ui-stack",
      props: { align: name },
      children: [{ tag: "ui-row", props: { align: name, justify: name }, children: [{ tag: "ui-button", props: { icon: name, size: name, tone: name } }] }],
    }));
    expect(read.ok).toBe(true);
  });

  it.each(PROTOTYPE_NAMES)("refuses %s as a tag, with or without the ui- prefix", (name) => {
    for (const tag of [name, `ui-${name}`]) {
      const read = parseUi(JSON.stringify({ tag }));
      expect(read.ok, tag).toBe(false);
    }
  });

  it.each(PROTOTYPE_NAMES)("keeps %s as an option value and a label, as plain data", (name) => {
    const read = parseUi(JSON.stringify({ tag: "ui-segmented", props: { options: [{ value: name, label: name }], value: name } }));
    expect(read.ok).toBe(true);
    if (read.ok) expect(JSON.stringify(read.value.root.props)).toContain(name);
  });
});

describe("numbers of any kind do not break the reader", () => {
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

  it("draws every component it reads: the shell's picture list holds each tag", () => {
    // A tag the reader accepts is a tag the shell draws (frameAnswer.ts), or the block would be refused whole.
    expect(PICTURE_TAGS.size).toBeGreaterThan(0);
    for (const tag of UI_TAGS) expect(PICTURE_TAGS.has(tag), tag).toBe(true);
    for (const tag of PICTURE_TAGS) expect(UI_TAGS as readonly string[], tag).toContain(tag);
  });
});
