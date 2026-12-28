// The HTML of a Markdown document (state/markdownHtml.ts): the few elements a README uses become
// the same safe nodes as its Markdown, under the same link and image checks; a store page and a
// reply keep their HTML as text. What a hostile document tries is in markdownHtml.hostile.test.ts,
// the drawing in markdownHtmlDrawn.test.ts.

import { describe, expect, it } from "vitest";
import { MAX_COLUMNS, MAX_IMAGES, MAX_IMAGE_SIDE, documentMarkdown, messageMarkdown, renderableMarkdown, type MdBlock } from "../src/state/markdown";
import { decodeReferences, htmlTokens } from "../src/state/markdownHtmlTokens";
import { parseJob } from "../src/state/markdownJob";
import { headingSlug } from "../src/state/markdownLinks";
import { wikiHrefs } from "../src/state/wikiLinks";
import { imagesOf, inlinesOf, linksOf, shownText } from "./markdownWalk";

const text = (value: string) => ({ t: "text" as const, value });
const p = (...children: unknown[]) => ({ t: "p", children });

const HEADER = `<div align="center">
  <img src="crates/papote-app/icons/icon.png" alt="Papote logo" width="120" height="120">

  <h1>Papote</h1>

  <p>
    <strong>The AI workspace you build by chatting</strong>
  </p>

  <p>
    <a href="#-features"><img src="https://img.shields.io/badge/Features-blue" alt="Features"></a>
    <a href="https://papotelabs.com/download/"><img src="https://img.shields.io/badge/Download-Windows" alt="Download for Windows"></a>
  </p>
</div>

After.
`;

describe("a README's HTML header", () => {
  it("becomes an aligned box of an image, a heading, paragraphs and links, with no tag left as text", () => {
    const tree = documentMarkdown(HEADER, 0, false, "README.md");
    expect(tree).toEqual([
      {
        t: "div",
        align: "center",
        children: [
          p({ t: "fileImage", path: "crates/papote-app/icons/icon.png", alt: "Papote logo", width: 120, height: 120 }),
          { t: "heading", level: 1, slug: "papote", children: [text("Papote")] },
          p({ t: "strong", children: [text("The AI workspace you build by chatting")] }),
          p(
            { t: "link", kind: "local", href: "#-features", title: null, children: [{ t: "picture", alt: "Features" }] },
            text(" "),
            { t: "link", kind: "external", href: "https://papotelabs.com/download/", title: null, children: [{ t: "picture", alt: "Download for Windows" }] },
          ),
        ],
      },
      p(text("After.")),
    ]);
    expect(shownText(tree)).not.toContain("<");
  });

  it("is plain data a worker can post back, and the same through a parse job", () => {
    const blocks = parseJob({ kind: "document", text: HEADER, headingOffset: 0, wikiLinks: false, path: "README.md" });
    expect(structuredClone(blocks)).toEqual(blocks);
    expect(blocks).toEqual(documentMarkdown(HEADER, 0, false, "README.md"));
  });

  it("stays text in a store page and in a reply", () => {
    for (const tree of [renderableMarkdown(HEADER), messageMarkdown(HEADER)]) {
      expect(tree.every((b) => b.t === "p")).toBe(true);
      expect(shownText(tree)).toContain('<div align="center">');
      expect(shownText(tree)).toContain("<strong>The AI workspace you build by chatting</strong>");
      expect(imagesOf(tree)).toEqual([]);
      expect(linksOf(tree)).toEqual([]);
    }
  });
});

describe("HTML around Markdown", () => {
  it("holds the Markdown between an opening tag and its closing tag, written as separate blocks", () => {
    const tree = documentMarkdown('<div align="center">\n\n# Title\n\n**bold** and `code`\n\n</div>\n\nafter');
    expect(tree).toEqual([
      {
        t: "div",
        align: "center",
        children: [
          { t: "heading", level: 1, slug: "title", children: [text("Title")] },
          p({ t: "strong", children: [text("bold")] }, text(" and "), { t: "code", value: "code" }),
        ],
      },
      p(text("after")),
    ]);
  });

  it("reads `align` on div, p and headings only, as left, center or right", () => {
    const tree = documentMarkdown('<p align="RIGHT">a</p>\n\n<h3 align="left">b</h3>\n\n<div align="justify">c</div>\n\n<p align="center">\n\n![x](x.png)\n\n</p>');
    expect(tree).toEqual([
      { t: "p", children: [text("a")], align: "end" },
      { t: "heading", level: 3, slug: "b", children: [text("b")], align: "start" },
      p(text("c")),
      { t: "div", align: "center", children: [p({ t: "fileImage", path: "x.png", alt: "x" })] },
    ]);
  });

  it("closes a tag left open at the end of the document, and drops a closing tag of nothing open", () => {
    expect(documentMarkdown('<div align="right">\n\ntext\n\n## More')).toEqual([
      { t: "div", align: "end", children: [p(text("text")), { t: "heading", level: 2, slug: "more", children: [text("More")] }] },
    ]);
    expect(documentMarkdown("</div>\n\n</p></b>\n\ntext **still** read")).toEqual([p(text("text "), { t: "strong", children: [text("still")] }, text(" read"))]);
    // An inline tag left open ends with its paragraph; the next one is untouched.
    expect(documentMarkdown("a <b>bold\n\nnext")).toEqual([p(text("a "), { t: "strong", children: [text("bold")] }), p(text("next"))]);
  });

  it("keeps a tag open inside a quote or a list item inside it", () => {
    const tree = documentMarkdown('> <div align="center">\n>\n> quoted\n\noutside');
    expect(tree).toEqual([{ t: "quote", children: [{ t: "div", align: "center", children: [p(text("quoted"))] }] }, p(text("outside"))]);
  });

  it("drops comments, as GitHub does", () => {
    expect(documentMarkdown("<!-- hidden <script>x</script> -->\n\nshown <!-- and this --> too")).toEqual([p(text("shown  too"))]);
    expect(documentMarkdown("<div>a<!-- never closed")).toEqual([p(text("a"))]);
  });
});

describe("inline HTML", () => {
  it("draws b, i, s, sub, sup, kbd, code and br among Markdown's own words", () => {
    const tree = documentMarkdown("H<sub>2</sub>O x<sup>2</sup> <kbd>Ctrl</kbd> <b>b</b> <i>i</i> <s>s</s> <strong>*both*</strong> <code>a &lt; b</code><br>next<br/>");
    expect(tree).toEqual([p(
      text("H"), { t: "sub", children: [text("2")] }, text("O x"), { t: "sup", children: [text("2")] }, text(" "),
      { t: "kbd", children: [text("Ctrl")] }, text(" "), { t: "strong", children: [text("b")] }, text(" "),
      { t: "em", children: [text("i")] }, text(" "), { t: "del", children: [text("s")] }, text(" "),
      { t: "strong", children: [{ t: "em", children: [text("both")] }] }, text(" "),
      { t: "code", value: "a < b" }, { t: "break" }, text("next"), { t: "break" },
    )]);
  });

  it("decodes character references in an HTML block's text, and leaves an unknown one as written", () => {
    expect(shownText(documentMarkdown("<p>&copy; 2026 &amp; &#x41;&#66; &unknown; &#0; a&nbsp;b</p>"))).toBe("\u00a9 2026 & AB &unknown; \ufffd a\u00a0b");
    expect(decodeReferences("&lt;&gt;&quot;&apos;&colon;&Tab;&NewLine;&#1114112;&#xD800;&constructor;&amp")).toBe("<>\"':\t\n\ufffd\ufffd&constructor;&amp");
  });

  it("reads a tag's kept attributes only, the first of a name, in any case and quoting", () => {
    expect(htmlTokens("<A HREF='x' href=\"y\" Title=t class=\"c\" style='color:red' id=i onclick=\"z()\" data-x>w</A >")).toEqual([
      { k: "open", tag: "a", attrs: new Map([["href", "x"], ["title", "t"]]) },
      { k: "text", value: "w" },
      { k: "close", tag: "a" },
    ]);
    expect(htmlTokens("a < b <3 <notatag> <div\n  align=center\n>")).toEqual([{ k: "text", value: "a < b <3 <notatag> " }, { k: "open", tag: "div", attrs: new Map([["align", "center"]]) }]);
  });
});

describe("links in HTML", () => {
  it("pass the document's own link check: local, https, and http only where the view opens it", () => {
    const md = '<a href="docs/x.md" title="The &quot;docs&quot;">local</a> <a href="https://papote.dev">web</a> <a href="http://plain.example">plain</a> <a name="top">anchor</a> <a href="#x"></a>';
    const tree = documentMarkdown(md);
    expect(inlinesOf(tree).filter((n) => n.t === "link")).toEqual([
      { t: "link", kind: "local", href: "docs/x.md", title: 'The "docs"', children: [text("local")] },
      { t: "link", kind: "external", href: "https://papote.dev/", title: null, children: [text("web")] },
    ]);
    expect(shownText(tree)).toBe("local web plain anchor ");
    expect(linksOf(documentMarkdown(md, 0, false, undefined, true))).toContainEqual({ kind: "external", href: "http://plain.example/" });
  });

  it("make no link inside a link, and a web image among a link's words a plain placeholder", () => {
    const tree = documentMarkdown('<a href="https://a.example"><a href="https://b.example">inner</a> <img src="https://ci.example/b.svg" alt="CI"> <img src="logo.png" alt="logo"></a>');
    expect(linksOf(tree)).toEqual([{ kind: "external", href: "https://a.example/" }]);
    expect(imagesOf(tree)).toEqual([{ t: "picture", alt: "CI" }, { t: "fileImage", path: "logo.png", alt: "logo" }]);
  });
});

describe("images in HTML", () => {
  it("pass the document's own image check, resolved against its folder, with a capped size", () => {
    const md = [
      '<img src="img/a.png" alt="A" width="120" height="80">',
      '<img src="https://ci.example/b.svg" height="20px">',
      '<img src="c.png" width="50%" height="0">',
      `<img src="d.png" width="99999" height="1">`,
      '<img alt="no address">',
      '<img src="http://plain.example/e.png" alt="E" width="10">',
    ].join("\n\n");
    expect(imagesOf(documentMarkdown(md, 0, false, "docs/README.md"))).toEqual([
      { t: "fileImage", path: "docs/img/a.png", alt: "A", width: 120, height: 80 },
      { t: "webImage", src: "https://ci.example/b.svg", host: "ci.example", alt: "", height: 20 },
      { t: "fileImage", path: "docs/c.png", alt: "" },
      { t: "fileImage", path: "docs/d.png", alt: "", width: MAX_IMAGE_SIDE, height: 1 },
      { t: "picture", alt: "no address" },
      { t: "picture", alt: "E" },
    ]);
  });

  it("are counted with Markdown's images: past MAX_IMAGES, placeholders", () => {
    const md = Array.from({ length: MAX_IMAGES + 4 }, (_, i) => (i % 2 === 0 ? `<img src="a${i}.png" alt="h${i}">` : `![m${i}](b${i}.png)`)).join("\n\n");
    const kinds = imagesOf(documentMarkdown(md)).map((n) => n.t);
    expect(kinds.filter((t) => t === "fileImage")).toHaveLength(MAX_IMAGES);
    expect(kinds.slice(MAX_IMAGES)).toEqual(["picture", "picture", "picture", "picture"]);
  });
});

describe("headings in HTML", () => {
  it("get the anchors of Markdown's headings, counted together, at the document's levels", () => {
    const tree = documentMarkdown("## Install\n\n<h2>Install</h2>\n\n<h1 align=\"center\">\u2728 <b>Features</b> &amp; more</h1>\n\n## Title <sub>beta</sub>", 1);
    expect(tree.map((b) => (b.t === "heading" ? [b.level, b.slug, b.align] : b.t))).toEqual([
      [3, "install", undefined],
      [3, "install-1", undefined],
      [2, "-features--more", "center"],
      [3, "title-beta", undefined],
    ]);
  });

  it("makes GitHub's anchors for headings that start with an emoji", () => {
    const tree = documentMarkdown("## \u2728 Features\n\n### \u{1F4AC} **Conversations & Agents**\n\n## \u{1F512} Security & Privacy\n\n## \u{1F528} Build from Source");
    expect(tree.map((b) => (b.t === "heading" ? b.slug : ""))).toEqual(["-features", "-conversations--agents", "-security--privacy", "-build-from-source"]);
    expect(headingSlug("\u2728 Features", new Map())).toBe("-features");
    expect(headingSlug("\u{1F4AC} Conversations & Agents", new Map())).toBe("-conversations--agents");
  });
});

describe("lists, quotes, details and tables in HTML", () => {
  it("reads ul, ol and li, an item ended by the next one", () => {
    expect(documentMarkdown("<ul>\n<li>one\n<li><p>two<li>three</li>\n</ul>\n<ol><li>a</li>loose</ol>")).toEqual([
      { t: "list", ordered: false, start: null, items: [{ checked: null, blocks: [p(text("one"))] }, { checked: null, blocks: [p(text("two"))] }, { checked: null, blocks: [p(text("three"))] }] },
      { t: "list", ordered: true, start: null, items: [{ checked: null, blocks: [p(text("a"))] }, { checked: null, blocks: [p(text("loose"))] }] },
    ]);
    // An item with no list around it is its blocks.
    expect(documentMarkdown("<li>alone</li>")).toEqual([p(text("alone"))]);
  });

  it("reads a blockquote and an hr", () => {
    expect(documentMarkdown("<blockquote>quoted <em>words</em></blockquote>\n<hr>")).toEqual([
      { t: "quote", children: [p(text("quoted "), { t: "em", children: [text("words")] })] },
      { t: "hr" },
    ]);
  });

  it("reads details with its summary, its Markdown inside, and `open`", () => {
    const tree = documentMarkdown("<details open>\n<summary>More <b>info</b></summary>\n\n- item\n\n</details>\n\n<details>hidden</details>");
    expect(tree).toEqual([
      {
        t: "details",
        open: true,
        summary: [text("More "), { t: "strong", children: [text("info")] }],
        children: [{ t: "list", ordered: false, start: null, items: [{ checked: null, blocks: [p(text("item"))] }] }],
      },
      { t: "details", open: false, summary: [], children: [p(text("hidden"))] },
    ]);
  });

  it("reads a simple table: a header row of th or in thead, cells of inline content, short rows padded", () => {
    const tree = documentMarkdown('<table>\n<thead><tr><th>Name</th><th>Shot</th></tr></thead>\n<tbody>\n<tr><td><b>a</b></td><td><img src="a.png" alt="A"><p>under</p></td></tr>\n<tr><td>b\n</tbody>\n</table>');
    expect(tree).toEqual([{
      t: "table",
      align: [null, null],
      head: [[text("Name")], [text("Shot")]],
      rows: [
        [[{ t: "strong", children: [text("a")] }], [{ t: "fileImage", path: "a.png", alt: "A" }, { t: "break" }, text("under")]],
        [[text("b")], []],
      ],
    }]);
  });

  it("reads a table without a header row, Markdown in its cells, and none of an empty table", () => {
    const tree = documentMarkdown("<table><tr><td>\n\n**left**\n\n</td><td>right</td></tr></table>\n\n<table></table>");
    expect(tree).toEqual([{ t: "table", align: [null, null], head: [], rows: [[[{ t: "strong", children: [text("left")] }], [text("right")]]] }]);
    // Blocks in a cell are its words, each on its own line: code, a list, a quote, a table, a details.
    const cell = documentMarkdown("<table><tr><td>\n\n```\ncode\n```\n\n- one\n- two\n\n> quoted\n\n| h |\n|---|\n| c |\n\n---\n\n<details><summary>sum</summary>in</details>\n\n</td></tr></table>");
    expect(cell).toMatchObject([{ t: "table", head: [] }]);
    expect(cell[0]?.t === "table" ? cell[0].rows[0]?.[0] : []).toEqual([
      { t: "code", value: "code" }, { t: "break" }, text("one"), { t: "break" }, text("two"), { t: "break" }, text("quoted"), { t: "break" },
      text("hc"), { t: "break" }, text("sum"), { t: "break" }, text("in"),
    ]);
    const wide = documentMarkdown(`<table><tr>${"<td>x</td>".repeat(500)}</tr></table>`);
    expect(wide[0]?.t === "table" ? wide[0].rows[0]?.length : 0).toBe(MAX_COLUMNS);
  });
});

describe("tags that are not allowed", () => {
  it("stay visible as their text, with what they hold", () => {
    for (const tag of ["script", "iframe", "style", "svg", "form", "input", "object", "embed", "span", "video", "button", "textarea", "link", "meta", "base"]) {
      const tree = documentMarkdown(`<${tag} src="x" onload="y()">in</${tag}>\n\nok <${tag}> inline`);
      const kinds = new Set<string>(tree.map((b) => b.t));
      inlinesOf(tree).forEach((n) => kinds.add(n.t));
      expect([...kinds], tag).toEqual(["p", "text"]);
      expect(shownText(tree), tag).toContain(`<${tag} src="x" onload="y()">in</${tag}>`);
      expect(shownText(tree), tag).toContain(`ok <${tag}> inline`);
    }
  });

  it("keep no attribute but the allowed ones: style, class, id and handlers are not in the tree", () => {
    const tree = documentMarkdown('<div align="center" style="position:fixed" class="x" id="y" onclick="z()"><img src="a.png" alt="A" onerror="alert(1)" style="x" srcset="b.png 2x"></div>');
    expect(tree).toEqual([{ t: "div", align: "center", children: [p({ t: "fileImage", path: "a.png", alt: "A" })] }]);
    expect(JSON.stringify(tree)).not.toMatch(/style|class|onclick|onerror|srcset|position/);
  });
});

describe("GitHub alerts", () => {
  const alert = (md: string): MdBlock | undefined => documentMarkdown(md)[0];

  it("draws a quote that starts with a marker line as an alert of that kind, without the marker", () => {
    expect(alert("> [!TIP]\n> **Instead of adding AI to your tools, add tools to your AI.**")).toEqual({
      t: "alert",
      kind: "tip",
      children: [p({ t: "strong", children: [text("Instead of adding AI to your tools, add tools to your AI.")] })],
    });
    for (const kind of ["note", "tip", "important", "warning", "caution"]) {
      expect(alert(`> [!${kind.toUpperCase()}]\n> Text.\n>\n> - more`)).toMatchObject({ t: "alert", kind, children: [p(text("Text.")), { t: "list" }] });
    }
    expect(alert("> [!note]  \n> after a hard break")).toEqual({ t: "alert", kind: "note", children: [p(text("after a hard break"))] });
    expect(alert("> [!WARNING]")).toEqual({ t: "alert", kind: "warning", children: [] });
    // A file saved with CRLF line ends.
    expect(alert("> [!NOTE]\r\n> Text.\r\n")).toEqual({ t: "alert", kind: "note", children: [p(text("Text."))] });
    expect(alert("> [!CAUTION]\n>\n> Second paragraph only.")).toEqual({ t: "alert", kind: "caution", children: [p(text("Second paragraph only."))] });
  });

  it("leaves any other quote a quote, and every quote of a store page or a reply", () => {
    for (const md of ["> [!NOTE] on the marker's line", "> [!OTHER]\n> text", "> text\n> [!NOTE]", "> **[!NOTE]**\n> text", "> - [!NOTE]"]) {
      expect(alert(md)?.t, md).toBe("quote");
    }
    expect(renderableMarkdown("> [!NOTE]\n> text")[0]?.t).toBe("quote");
    expect(messageMarkdown("> [!NOTE]\n> text")[0]?.t).toBe("quote");
    expect(shownText(messageMarkdown("> [!NOTE]\n> text"))).toContain("[!NOTE]");
  });
});

describe("wiki links in HTML", () => {
  it("are drawn in an HTML block's words too, and found under a div, a details and an alert", () => {
    const tree = documentMarkdown('<div align="center">[[Page]] <b>[[Bold|b]]</b></div>\n\n<details><summary>[[Sum]]</summary>\n\n[[In]]\n\n</details>\n\n> [!NOTE]\n> [[Noted]]', 0, true);
    expect(wikiHrefs(tree)).toEqual(["Page", "Bold", "Sum", "In", "Noted"]);
    // Without `wikiLinks`, the brackets stay text.
    expect(shownText(documentMarkdown("<p>[[Page]]</p>"))).toBe("[[Page]]");
    // None in a link's words.
    expect(wikiHrefs(documentMarkdown('<a href="x.md">[[Page]]</a>', 0, true))).toEqual([]);
  });
});
