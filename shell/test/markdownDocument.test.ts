// `ui-markdown`'s tree (documentMarkdown) and its link rules (markdownLinks.ts): what a README
// needs, and what a hostile document tries. The drawing itself is checked in the browser.

import { describe, expect, it } from "vitest";
import { growthRatio, linearLimit } from "./timing";
import { MAX_COLUMNS, MAX_DOCUMENT, documentMarkdown, renderableMarkdown, type MdBlock, type MdInline } from "../src/state/markdown";
import { followLocal, headingSlug, localHref, resolveLocal } from "../src/state/markdownLinks";

/** Every inline of a tree, depth first, table cells and list items included. */
function inlinesOf(blocks: MdBlock[]): MdInline[] {
  const out: MdInline[] = [];
  const walkInline = (n: MdInline) => {
    out.push(n);
    if (n.t === "strong" || n.t === "em" || n.t === "del" || n.t === "link") n.children.forEach(walkInline);
  };
  const walk = (b: MdBlock) => {
    if (b.t === "p" || b.t === "heading") b.children.forEach(walkInline);
    else if (b.t === "quote") b.children.forEach(walk);
    else if (b.t === "list") b.items.forEach((i) => { i.blocks.forEach(walk); });
    else if (b.t === "table") [b.head, ...b.rows].forEach((row) => { row.forEach((cell) => { cell.forEach(walkInline); }); });
  };
  blocks.forEach(walk);
  return out;
}
const linksOf = (md: string) =>
  inlinesOf(documentMarkdown(md)).flatMap((n) => (n.t === "link" ? [{ kind: n.kind, href: n.href }] : []));

const README = `# Papote

A [Tauri](https://tauri.app) app. See [setup](docs/setup.md#install) and [below](#usage).

## Install

1. Clone it
2. Run \`pnpm install\`
   - nested
     - deeper

- [x] done
- [ ] not done

> A quote with **bold**, *em* and ~~struck~~ text.

| Name | Size |
|:-----|-----:|
| a.md | 12 |

\`\`\`rust
fn main() {}
\`\`\`

---

## Install

![logo](docs/logo.png) ![badge](https://img.shields.io/x.svg)
`;

describe("a README, as it should be", () => {
  const tree = documentMarkdown(README);

  it("keeps every block a README uses", () => {
    expect(tree.map((b) => b.t)).toEqual(["heading", "p", "heading", "list", "list", "quote", "table", "pre", "hr", "heading", "p"]);
  });

  it("keeps the headings' own levels, with GitHub's anchors, a repeated one numbered", () => {
    const headings = tree.flatMap((b) => (b.t === "heading" ? [[b.level, b.slug]] : []));
    expect(headings).toEqual([[1, "papote"], [2, "install"], [2, "install-1"]]);
    const all = documentMarkdown("# 1\n## 2\n### 3\n#### 4\n##### 5\n###### 6");
    expect(all.map((b) => (b.t === "heading" ? b.level : 0))).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it("shifts headings by an offset, never past h6", () => {
    const shifted = documentMarkdown("# a\n\n##### e\n\n> # in a quote", 2);
    expect(shifted[0]).toMatchObject({ t: "heading", level: 3 });
    expect(shifted[1]).toMatchObject({ t: "heading", level: 6 });
    expect(shifted[2]).toMatchObject({ t: "quote", children: [{ t: "heading", level: 3 }] });
  });

  it("keeps nested and ordered lists, and task items with their box", () => {
    const [ordered, tasks] = tree.filter((b) => b.t === "list");
    expect(ordered).toMatchObject({ ordered: true, start: 1 });
    if (ordered?.t !== "list") throw new Error("no list");
    expect(ordered.items[1]?.blocks[1]).toMatchObject({ t: "list", ordered: false, items: [{ checked: null }] });
    expect(tasks).toMatchObject({ items: [{ checked: true }, { checked: false }] });
  });

  it("keeps a table with its alignment, a code block with its language, strikethrough", () => {
    expect(tree.find((b) => b.t === "table")).toEqual({
      t: "table",
      align: ["start", "end"],
      head: [[{ t: "text", value: "Name" }], [{ t: "text", value: "Size" }]],
      rows: [[[{ t: "text", value: "a.md" }], [{ t: "text", value: "12" }]]],
    });
    expect(tree.find((b) => b.t === "pre")).toEqual({ t: "pre", value: "fn main() {}", lang: "rust" });
    expect(inlinesOf(tree).some((n) => n.t === "del")).toBe(true);
  });

  it("keeps https links as external, relative links and anchors as local", () => {
    expect(linksOf(README)).toEqual([
      { kind: "external", href: "https://tauri.app/" },
      { kind: "local", href: "docs/setup.md#install" },
      { kind: "local", href: "#usage" },
    ]);
  });

  it("keeps a workspace image as a file to load and a web image as one to load on a click", () => {
    const pictures = inlinesOf(tree).filter((n) => n.t === "picture" || n.t === "image" || n.t === "fileImage" || n.t === "webImage");
    expect(pictures).toEqual([
      { t: "fileImage", path: "docs/logo.png", alt: "logo" },
      { t: "webImage", src: "https://img.shields.io/x.svg", host: "img.shields.io", alt: "badge" },
    ]);
  });

  it("pads a short table row and drops columns past the cap", () => {
    const short = documentMarkdown("| a | b |\n|---|---|\n| 1 |");
    expect(short[0]).toMatchObject({ t: "table", rows: [[[{ t: "text", value: "1" }], []]] });
    const wide = documentMarkdown(`${"|x".repeat(500)}|\n${"|-".repeat(500)}|\n${"|1".repeat(500)}|`);
    expect(wide[0]).toMatchObject({ t: "table" });
    if (wide[0]?.t !== "table") throw new Error("no table");
    expect(wide[0].head).toHaveLength(MAX_COLUMNS);
    expect(wide[0].rows[0]).toHaveLength(MAX_COLUMNS);
  });
});

describe("a hostile document", () => {
  it("keeps no link of another scheme: file:, http:, mailto:, javascript:, data:, protocol-relative", () => {
    const md = [
      "[a](file:///etc/passwd) [b](http://example.com) [c](mailto:x@y.z) [d](javascript:alert(1))",
      "[e](&#106;avascript:alert(1)) [f](data:text/html,x) [g](//evil.example/x) [h](C:/Windows) [i](a\\b.md)",
      "<a href=\"file:///etc/passwd\">raw</a> <a href=\"javascript:alert(1)\">raw</a> www.example.com",
    ].join("\n\n");
    expect(linksOf(md)).toEqual([]);
    // An HTML link passes the same check as a Markdown one (markdownHtml.test.ts): a relative one is local.
    expect(linksOf("<a href=\"docs/x.md\">raw</a>")).toEqual([{ kind: "local", href: "docs/x.md" }]);
  });

  it("keeps a tag that is not allowed as text, and of an allowed one only what the tree carries", () => {
    const tree = documentMarkdown("<script>alert(1)</script>\n\nhi <img src=x onerror=alert(1)>");
    const text = inlinesOf(tree).map((n) => (n.t === "text" ? n.value : "")).join("");
    expect(text).toContain("<script>alert(1)</script>");
    // The image is the workspace's file `x`, under the image check; its handler is nowhere.
    expect(inlinesOf(tree).filter((n) => n.t !== "text")).toEqual([{ t: "fileImage", path: "x", alt: "" }]);
    expect(JSON.stringify(tree)).not.toContain("onerror");
    // A store page keeps both as text.
    const store = inlinesOf(renderableMarkdown("<script>alert(1)</script>\n\nhi <img src=x onerror=alert(1)>"));
    expect(store.every((n) => n.t === "text")).toBe(true);
    expect(store.map((n) => (n.t === "text" ? n.value : "")).join("")).toContain("<img src=x onerror=alert(1)>");
  });

  // Parsing the whole 512 KiB takes about 2 s alone and past vitest's 5 s default under coverage.
  it("cuts a document past 512 KiB", () => {
    const tree = documentMarkdown(`${"a".repeat(MAX_DOCUMENT)}TAIL`);
    expect(JSON.stringify(tree)).not.toContain("TAIL");
  }, 60_000);

  it("parses pipes, markers and stars in linear time: eight times the text takes about eight times as long", () => {
    // 8 KiB to 64 KiB: a quadratic parse takes about 64 times as long, three times the limit, and a
    // linear one passes slowed down 2.5 times. Far past every cap of tame() (12 markers, runs of 24),
    // and small enough to stay well within the budget under coverage on a loaded runner: the
    // 128 KiB to 512 KiB this used to time took more than a minute there.
    const k = 8;
    const sizes: Record<string, (n: number) => string> = {
      pipes: (n) => "|".repeat(n),
      markers: (n) => "> - ".repeat(n / 4),
      table: (n) => `${"|a".repeat(n / 8)}|\n${"|-".repeat(n / 8)}|`,
      stars: (n) => "*".repeat(n),
    };
    for (const [name, text] of Object.entries(sizes)) {
      const ratio = growthRatio((n) => { const md = text(n); return () => { documentMarkdown(md); }; }, 8 * 1024, k);
      expect(ratio, name).toBeLessThan(linearLimit(k));
    }
  }, 60_000);

  it("gives a store page none of a document's local links", () => {
    const tree = renderableMarkdown("[a](docs/a.md) [b](#x) [c](https://papote.dev)");
    expect(inlinesOf(tree).flatMap((n) => (n.t === "link" ? [n.href] : []))).toEqual(["https://papote.dev/"]);
  });
});

describe("local links", () => {
  it("accepts relative paths, root paths and anchors only", () => {
    expect(localHref(" docs/a.md ")).toBe("docs/a.md");
    expect(localHref("#x")).toBe("#x");
    expect(localHref("/docs/a.md")).toBe("/docs/a.md");
    for (const bad of ["", "https://x.y", "file:a", "C:/x", "//h/x", "a\\b", "a\u0000b", "x".repeat(5000)]) expect(localHref(bad)).toBeNull();
  });

  it("resolves against the document's folder, from the root for /, with its anchor decoded", () => {
    expect(resolveLocal("setup.md#Get%20started", "docs/README.md")).toEqual({ path: "docs/setup.md", anchor: "Get started" });
    expect(resolveLocal("../src/./main.rs?plain=1", "docs/guide/README.md")).toEqual({ path: "docs/src/main.rs" });
    expect(resolveLocal("/LICENSE", "docs/README.md")).toEqual({ path: "LICENSE" });
    expect(resolveLocal("my%20notes.md", undefined)).toEqual({ path: "my notes.md" });
    expect(resolveLocal("#x", "README.md")).toEqual({ anchor: "x" });
    // Above the root: no path to open.
    expect(resolveLocal("../../x.md", "docs/README.md")).toEqual({});
  });

  it("knows a link to this document, so its anchor is scrolled to here", () => {
    expect(followLocal("#usage", "README.md")).toEqual({ anchor: "usage", here: true });
    expect(followLocal("./README.md#usage", "README.md")).toEqual({ path: "README.md", anchor: "usage", here: true });
    expect(followLocal("other.md#usage", "README.md")).toMatchObject({ path: "other.md", here: false });
    expect(followLocal("../../x.md", "docs/README.md")).toEqual({ here: false });
  });

  it("makes GitHub's heading anchors", () => {
    const seen = new Map<string, number>();
    expect(headingSlug("Getting Started!", seen)).toBe("getting-started");
    expect(headingSlug("Getting Started?", seen)).toBe("getting-started-1");
    expect(headingSlug("Getting  Started", seen)).toBe("getting--started");
    expect(headingSlug("Ünïcode & `code`", seen)).toBe("ünïcode--code");
    expect(headingSlug("snake_case", seen)).toBe("snake_case");
  });
});
