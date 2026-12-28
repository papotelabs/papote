// The HTML of a Markdown document as a hostile README writes it (state/markdownHtml.ts): scripts
// and handlers, schemes hidden behind character references, tags never closed by the thousand,
// nesting without end, Object.prototype names. Each is read in linear time into the same safe
// nodes; none becomes an element, an attribute or a link the document's own checks refuse.

import { describe, expect, it } from "vitest";
import { MAX_COLUMNS, MAX_DEPTH, MAX_IMAGES, documentMarkdown, renderableMarkdown, type MdBlock } from "../src/state/markdown";
import { MAX_OPEN } from "../src/state/markdownHtml";
import { MAX_ATTRIBUTE, htmlTokens } from "../src/state/markdownHtmlTokens";
import { blockDepth, imagesOf, inlinesOf, linksOf, shownText } from "./markdownWalk";
import { callsOf, linearSteps, parserSteps } from "./steps";

/** The kinds of node a tree may hold: every one MarkdownTree.tsx draws as a fixed element. */
const KINDS = new Set([
  "p", "heading", "pre", "quote", "list", "table", "hr", "div", "details", "alert",
  "text", "code", "strong", "em", "del", "sub", "sup", "kbd", "link", "image", "fileImage", "webImage", "picture", "wiki", "break",
]);
const kindsOf = (tree: readonly MdBlock[]): string[] => [...new Set([...JSON.stringify(tree).matchAll(/"t":"([^"]*)"/g)].map((m) => m[1] ?? ""))];

describe("scripts and handlers", () => {
  it("keeps <script> as visible text and an <img onerror> as an image without its handler", () => {
    const tree = documentMarkdown("<script>alert(1)</script>\n\nhi <img src=x onerror=alert(1)>\n\n<img src=\"x\" onerror=\"alert(1)\" onload='alert(2)'>");
    expect(shownText(tree)).toContain("<script>alert(1)</script>");
    expect(imagesOf(tree)).toEqual([{ t: "fileImage", path: "x", alt: "" }, { t: "fileImage", path: "x", alt: "" }]);
    expect(JSON.stringify(tree)).not.toMatch(/onerror|onload|alert\(2\)/);
    expect(kindsOf(tree).every((k) => KINDS.has(k))).toBe(true);
  });

  it("makes only known kinds of node out of every tag there is", () => {
    const tags = ["script", "style", "iframe", "object", "embed", "svg", "math", "form", "input", "button", "select", "textarea", "link", "meta", "base", "template", "noscript", "frame", "frameset", "applet", "audio", "video", "source", "canvas", "dialog", "marquee", "body", "html", "head", "title", "xmp", "plaintext", "constructor", "tostring"];
    const md = tags.map((t) => `<${t} href="javascript:alert(1)" src="javascript:alert(1)" onclick="alert(1)">x</${t}>`).join("\n\n");
    const tree = documentMarkdown(md);
    expect(kindsOf(tree).every((k) => KINDS.has(k))).toBe(true);
    expect(linksOf(tree)).toEqual([]);
    expect(imagesOf(tree)).toEqual([]);
    for (const t of tags) expect(shownText(tree), t).toContain(`<${t} `);
  });

  it("reads a tag inside a not-allowed one as what it is, never as that element's content", () => {
    const tree = documentMarkdown('<script><a href="javascript:alert(1)">x</a><img src="data:image/svg+xml,<svg onload=alert(1)>"></script>');
    expect(linksOf(tree)).toEqual([]);
    expect(imagesOf(tree)).toEqual([{ t: "picture", alt: "" }]);
  });
});

describe("links and images behind disguises", () => {
  const hrefs = [
    "javascript:alert(1)", "JaVaScRiPt:alert(1)", " javascript:alert(1)", "&#106;avascript:alert(1)", "&#x6A;avascript:alert(1)", "&#0000106avascript:alert(1)",
    "javascript&colon;alert(1)", "jav&#x09;ascript:alert(1)", "jav&Tab;ascript:alert(1)", "jav&NewLine;ascript:alert(1)", "&#1;javascript:alert(1)",
    "data:text/html;base64,PHNjcmlwdD4=", "vbscript:msgbox(1)", "file:///etc/passwd", "//evil.example/x", "&sol;&sol;evil.example", "\\\\evil\\share", "&bsol;&bsol;evil",
    "mailto:a@b.c", "blob:https://x.example/1", "papote:tab", "https://user:pass@evil.example/", "https&colon;//user@evil.example",
  ];

  it("keeps no link of a scheme the document refuses, however its address is written", () => {
    for (const href of hrefs) {
      for (const quote of ['"', "'"]) {
        const tree = documentMarkdown(`<a href=${quote}${href}${quote}>x</a>\n\ntext <a href=${quote}${href}${quote}>y</a>`);
        for (const l of linksOf(tree)) {
          // What is left is a relative address the view is asked about, never a scheme, a host or a backslash.
          expect(l.kind, href).toBe("local");
          expect(/^[a-z][a-z0-9+.-]*:/i.test(l.href) || l.href.startsWith("//") || l.href.includes("\\"), href).toBe(false);
        }
        expect(shownText(tree), href).toBe("xtext y");
      }
    }
    expect(linksOf(documentMarkdown(hrefs.map((h) => `<a href="${h}">x</a>`).join(" ")))).toEqual([]);
  });

  it("loads no image of those addresses: each is a plain placeholder", () => {
    for (const src of [...hrefs, "data:image/png;base64,AAAA", "http://plain.example/a.png", "../../etc/passwd", "%2e%2e/%2e%2e/x.png", "C:/Windows/x.png"]) {
      expect(imagesOf(documentMarkdown(`<img src="${src}" alt="x" width="10">`, 0, false, "README.md")), src).toEqual([{ t: "picture", alt: "x" }]);
    }
  });

  it("decodes a reference before the check, so a hidden https address is checked as itself", () => {
    expect(linksOf(documentMarkdown('<a href="https&colon;&sol;&sol;ok.example&sol;p">x</a>'))).toEqual([{ kind: "external", href: "https://ok.example/p" }]);
    expect(linksOf(documentMarkdown('<a href="&#104;ttps://ok.example/?a=1&amp;b=2">x</a>'))).toEqual([{ kind: "external", href: "https://ok.example/?a=1&b=2" }]);
  });

  it("loads at most MAX_IMAGES images of one HTML block", () => {
    const tree = documentMarkdown(`<p>${Array.from({ length: MAX_IMAGES * 3 }, (_, i) => `<img src="a${i}.png">`).join("")}</p>`);
    expect(imagesOf(tree).filter((n) => n.t !== "picture")).toHaveLength(MAX_IMAGES);
    expect(imagesOf(tree)).toHaveLength(MAX_IMAGES * 3);
  });
});

describe("tags never closed, and nesting without end", () => {
  it("keeps the rest of the document readable after thousands of unclosed and stray tags", () => {
    // About 2,000 tags of each flood, forty times MAX_OPEN: the parser takes some 25 µs a tag among
    // words, so the 8,000 and 9,000 this used to read took 0.4 s alone and past 4 s under load.
    const md = `${"<div>".repeat(5000)}\n\n${"</b></p></div></table>".repeat(500)}\n\n# Still a heading\n\n${"<b><i><a href=x>".repeat(700)}\n\nlast words`;
    const tree = documentMarkdown(md);
    expect(JSON.stringify(tree)).toContain('"slug":"still-a-heading"');
    expect(shownText(tree)).toContain("last words");
    expect(shownText(tree)).not.toContain("<");
  });

  it("nests elements to MAX_DEPTH, the ones opened deeper dropped with their content kept", () => {
    // About 2,000 tags of each nest, forty times MAX_OPEN and far past MAX_DEPTH. The time is the
    // parser's and grows in step with the tags (64, 93, 220 and 428 ms for 5,000 to 40,000
    // blockquote openers), so the 6,000 to 10,000 tags of each nest this used to read took past 5 s
    // under load with coverage.
    const deep = documentMarkdown(`${"<blockquote>".repeat(1000)}deep${"</blockquote>".repeat(1000)}\n\nafter`);
    expect(blockDepth(deep)).toBe(MAX_DEPTH + 1);
    expect(shownText(deep)).toBe("deepafter");
    expect(deep.at(-1)).toEqual({ t: "p", children: [{ t: "text", value: "after" }] });
    const inline = documentMarkdown(`x ${"<b>".repeat(MAX_OPEN * 4)}deep`);
    expect(inlinesOf(inline).filter((n) => n.t === "strong")).toHaveLength(MAX_DEPTH);
    expect(shownText(inline)).toBe("x deep");
    // Markdown quotes around HTML around Markdown quotes: one depth for both.
    const mixed = documentMarkdown(`${"> <blockquote>\n".repeat(40)}\n${"> ".repeat(40)}text`);
    expect(blockDepth(mixed)).toBeLessThanOrEqual(MAX_DEPTH + 2);
    // Parts with no parent (an item without a list, a cell without a table) under the deepest quote: plain text.
    const stray = documentMarkdown(`${"> ".repeat(MAX_DEPTH)}<td><li><b>deep</b> words`);
    expect(blockDepth(stray)).toBeLessThanOrEqual(MAX_DEPTH + 2);
    expect(shownText(stray)).toBe("deep words");
    expect(inlinesOf(stray).every((n) => n.t === "text")).toBe(true);
    // A list's items and a table's parts cost no level: a table in a list in a details still draws its cell's link.
    const real = documentMarkdown('<div align="center"><details><ul><li><table><tbody><tr><td><a href="x.md"><sub><b>name</b></sub></a></td></tr></tbody></table></li></ul></details></div>');
    expect(JSON.stringify(real)).toContain('"t":"sub","children":[{"t":"strong"');
    expect(linksOf(real)).toEqual([{ kind: "local", href: "x.md" }]);
    expect(() => documentMarkdown(`${"<details><summary>".repeat(1000)}x`)).not.toThrow();
    expect(() => documentMarkdown(`${"<table><tr><td>".repeat(700)}x`)).not.toThrow();
    expect(() => documentMarkdown(`${"<ul><li>".repeat(1000)}x`)).not.toThrow();
  });

  it("keeps a table to its column cap and a tag with an over-long attribute as text", () => {
    const wide = documentMarkdown(`<table>${`<tr>${"<td>x".repeat(5000)}</tr>`.repeat(3)}</table>`);
    expect(wide[0]?.t === "table" ? [wide[0].align.length, wide[0].rows.length] : []).toEqual([MAX_COLUMNS, 3]);
    const long = `<a href="${"a".repeat(MAX_ATTRIBUTE + 1)}">x</a>`;
    expect(linksOf(documentMarkdown(long))).toEqual([]);
    expect(shownText(documentMarkdown(long))).toContain('<a href="aaaa');
    expect(htmlTokens(`<a ${"x=1 ".repeat(50_000)}href="ok.md">`)).toEqual([{ k: "open", tag: "a", attrs: new Map([["href", "ok.md"]]) }]);
  });

  it("reads Object.prototype names as plain names", () => {
    const tree = documentMarkdown('<p><a href="constructor" title="__proto__" constructor="x" __proto__="y" toString>&constructor; &__proto__; &toString;</a></p>\n\n<h2>__proto__</h2>\n\n<h2>__proto__</h2>');
    expect(inlinesOf(tree).find((n) => n.t === "link")).toMatchObject({ kind: "local", href: "constructor", title: "__proto__" });
    expect(shownText(tree)).toContain("&constructor; &__proto__; &toString;");
    expect(tree.flatMap((b) => (b.t === "heading" ? [b.slug] : []))).toEqual(["__proto__", "__proto__-1"]);
    expect(({} as Record<string, unknown>).href).toBeUndefined();
  });

  const FLOODS = ["<div>", "<b>", "</div>", "<p", "<a href=\"", "<a b='<a b=\"", "<a b=\"'\" c='\"' ", "<img src=x ", "<a href=x>", "<sub>a</sub>", "<!--", "<!-->", "&amp;", "&#x41;&", "<table><tr><td>", "<li>", "<details><summary>", "<h1>", "< ", "<div align=center>a</div>"];

  it("scans floods of tags, quotes, comments and references in steps that grow with their length", () => {
    // Steps, not time, so a machine under load changes nothing: each is one match tried by the
    // scanner. Eight times the text takes eight times the steps; a rescan would take about 64 times.
    // Counted by a plain wrapper (steps.ts): a spy's records took most of this test's time.
    const steps = (html: string) => callsOf(RegExp.prototype, "exec", () => { htmlTokens(html); });
    for (const unit of FLOODS) {
      const small = steps(unit.repeat(1000));
      expect(steps(unit.repeat(8000)), JSON.stringify(unit)).toBeLessThanOrEqual(small * 8 + 16);
    }
  });

  it("parses HTML openers never ended among a paragraph's words in linear time", () => {
    // The parser reads each `<!--`, `<?`, `<!x` or `<![CDATA[` to the paragraph's end before it
    // gives up: untamed (markdownGuard.ts's limitOpenHtml out of tame), quadratic. Steps, not time
    // (steps.ts): eight times the text takes about eight times the parser's steps, not sixty-four.
    const k = 8;
    for (const unit of ["<!--", "<?", "<!a", "<![CDATA["]) {
      const of = (n: number) => `x ${unit.repeat(Math.ceil(n / unit.length))}`;
      for (const [name, read] of [["document", (text: string) => documentMarkdown(text, 0, true)], ["store", renderableMarkdown]] as const) {
        const small = parserSteps(() => read(of(1000)));
        const large = parserSteps(() => read(of(1000 * k)), { compare: false });
        expect(small, `${name} ${unit}`).toBeGreaterThan(0);
        expect(large, `${name} ${unit}`).toBeLessThanOrEqual(small * linearSteps(k));
      }
    }
    // A ceiling, not a wait: the steps are the claim, and the counted reads take 0.5 s here.
  }, 30_000);

  // A test for each flood: the forty documents in one took 3.5 to 7 s in the coverage run. Among a
  // paragraph's words, the parser read each `<!--` to the paragraph's end until tame's guard
  // (markdownGuard.ts, tested in markdownGuard.test.ts): 0.3 s for this one alone, past 5 s under load.
  it.each(FLOODS)("draws a flood of %j as known nodes only, as a block and among a paragraph's words", (unit) => {
    for (const lead of ["<div>", "x "]) {
      const tree = documentMarkdown(lead + unit.repeat(1000));
      expect(kindsOf(tree).every((k) => KINDS.has(k)), lead + unit).toBe(true);
    }
  });
});
