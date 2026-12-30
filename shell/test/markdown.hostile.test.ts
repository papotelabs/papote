// A plugin's Markdown (`about`, `releaseNotes`) is the plugin author's text: the backend checks
// neither raw HTML nor link schemes. These are what a hostile author would try.

import { describe, expect, it } from "vitest";
import { MAX_DEPTH, MAX_INDENT, MAX_MARKDOWN, MAX_MARKERS, MAX_RUN, renderableMarkdown, tame, type MdBlock, type MdInline } from "../src/state/markdown";
import { linearSteps, movedItems, parserSteps } from "./steps";

/** Every inline of a tree, depth first. */
function inlinesOf(blocks: MdBlock[]): MdInline[] {
  const out: MdInline[] = [];
  const walkInline = (n: MdInline) => {
    out.push(n);
    if (n.t === "strong" || n.t === "em" || n.t === "link") n.children.forEach(walkInline);
  };
  const walk = (b: MdBlock) => {
    if (b.t === "p" || b.t === "heading") b.children.forEach(walkInline);
    else if (b.t === "quote") b.children.forEach(walk);
    else if (b.t === "list") b.items.forEach((i) => { i.blocks.forEach(walk); });
  };
  blocks.forEach(walk);
  return out;
}
const links = (md: string) =>
  inlinesOf(renderableMarkdown(md)).flatMap((n) => (n.t === "link" ? [n.href] : []));
const images = (md: string, listed: string[] = []) =>
  inlinesOf(renderableMarkdown(md, listed)).flatMap((n) => (n.t === "image" ? [n.path] : []));
const text = (md: string) => inlinesOf(renderableMarkdown(md)).map((n) => (n.t === "text" || n.t === "code" ? n.value : "")).join("");

describe("Markdown, as it should be", () => {
  it("renders paragraphs, emphasis, code, lists, headings and https links", () => {
    const blocks = renderableMarkdown("# Title\n\nSome **bold** and *it* and `code`.\n\n- one\n- [two](https://papote.dev)\n\n1. a\n2. b\n\n```\nx < y\n```");
    expect(blocks.map((b) => b.t)).toEqual(["heading", "p", "list", "list", "pre"]);
    expect(blocks[0]).toMatchObject({ t: "heading", level: 3 });
    expect(blocks[2]).toMatchObject({ ordered: false });
    expect(blocks[3]).toMatchObject({ ordered: true, start: 1 });
    expect(blocks[4]).toEqual({ t: "pre", value: "x < y", lang: null });
    expect(links("[two](https://papote.dev)")).toEqual(["https://papote.dev/"]);
  });

  it("shows an image aboutImages lists, by its path", () => {
    expect(images("![The Dice tab](screenshots/tab.png)", ["screenshots/tab.png"])).toEqual(["screenshots/tab.png"]);
  });
});

describe("raw HTML is off", () => {
  it("keeps <script> as visible text, never an element", () => {
    const blocks = renderableMarkdown("<script>alert(1)</script>\n\nok");
    expect(JSON.stringify(blocks)).not.toMatch(/"t":"(script|html)"/);
    expect(text("<script>alert(1)</script>")).toContain("<script>alert(1)</script>");
  });

  it("keeps an inline tag with an event handler as text", () => {
    const md = 'Hi <img src=x onerror="alert(1)"> there <a href="javascript:alert(1)">x</a>';
    expect(images(md, ["x"])).toEqual([]);
    expect(links(md)).toEqual([]);
    expect(text(md)).toContain('<img src=x onerror="alert(1)">');
  });

  it("keeps an HTML block, comments and iframes as text", () => {
    for (const md of ["<div onclick=\"x()\">\nhi\n</div>", "<!-- <script>x</script> -->", "<iframe src=\"https://evil.dev\"></iframe>", "<style>body{display:none}</style>"]) {
      const blocks = renderableMarkdown(md);
      expect(blocks.every((b) => b.t === "p"), md).toBe(true);
      expect(links(md)).toEqual([]);
    }
  });
});

describe("links open https only", () => {
  it("drops javascript:, data: and vbscript: links, keeping their text", () => {
    for (const md of [
      "[x](javascript:alert(1))",
      "[x](JAVASCRIPT:alert(1))",
      "[x](data:text/html;base64,PHNjcmlwdD4=)",
      "[x](vbscript:msgbox(1))",
      "[x](http://papote.dev)",
      "[x](//evil.dev)",
      "[x](/settings)",
      "[x](file:///C:/Windows)",
      "[x](mailto:a@b.c)",
      "[x](<javascript:alert(1)>)",
      "[x]( javascript:alert(1) )",
    ]) {
      expect(links(md), md).toEqual([]);
      expect(text(md), md).toBe("x");
    }
  });

  it("drops an entity-encoded or escaped scheme, once the parser has decoded it", () => {
    for (const md of [
      "[x](&#106;avascript:alert(1))",
      "[x](&#x6A;avascript:alert(1))",
      "[x](javascript&colon;alert(1))",
      "[x](java&#x09;script:alert(1))",
      "[x](jav\\ascript:alert(1))",
      "[x](%6Aavascript:alert(1))",
      "[x](https&#58;//evil.dev)",
    ]) {
      const found = links(md);
      expect(found.every((h) => h.startsWith("https://")), md).toBe(true);
      expect(found.some((h) => /javascript/i.test(h)), md).toBe(false);
    }
  });

  it("checks autolinks the same way", () => {
    expect(links("<https://papote.dev/x>")).toEqual(["https://papote.dev/x"]);
    expect(links("<javascript:alert(1)>")).toEqual([]);
    expect(links("<data:text/html,hi>")).toEqual([]);
    expect(links("<vbscript:x>")).toEqual([]);
    expect(links("<mailto:a@b.c>")).toEqual([]);
    // CommonMark has no bare-URL autolinks: plain text stays text.
    expect(links("see www.evil.dev or javascript:alert(1)")).toEqual([]);
  });

  it("resolves reference-style links through the same check", () => {
    expect(links("[x][a]\n\n[a]: https://papote.dev")).toEqual(["https://papote.dev/"]);
    expect(links("[x][A]\n\n[a]: javascript:alert(1)")).toEqual([]);
    expect(links("[x]\n\n[x]: data:text/html,hi")).toEqual([]);
    expect(links("[x][]\n\n[x]: <vbscript:x>")).toEqual([]);
    // The first definition wins, as in CommonMark.
    expect(links("[x][a]\n\n[a]: https://good.dev\n[a]: javascript:alert(1)")).toEqual(["https://good.dev/"]);
    // An undefined reference is its text.
    expect(text("[x][nope]")).toBe("[x][nope]");
  });

  it("never lets a link title or text become markup", () => {
    const blocks = renderableMarkdown('[<b>x</b>](https://papote.dev "\\" onmouseover=alert(1)")');
    const link = inlinesOf(blocks).find((n) => n.t === "link");
    expect(link).toMatchObject({ t: "link", href: "https://papote.dev/", title: '" onmouseover=alert(1)' });
    expect(text('[<b>x</b>](https://papote.dev)')).toBe("<b>x</b>");
  });
});

describe("images show only aboutImages", () => {
  it("drops remote, absolute, escaping and data images, keeping their alt text", () => {
    const listed = ["screenshots/tab.png"];
    for (const md of [
      "![alt](https://evil.dev/track.png)",
      "![alt](/etc/passwd)",
      "![alt](../../secret.png)",
      "![alt](data:image/svg+xml;base64,PHN2Zz4=)",
      "![alt](javascript:alert(1))",
      "![alt](screenshots/other.png)",
      "![alt][r]\n\n[r]: https://evil.dev/x.png",
    ]) {
      expect(images(md, listed), md).toEqual([]);
      expect(text(md), md).toBe("alt");
    }
    expect(images("![a][r]\n\n[r]: screenshots/tab.png", listed)).toEqual(["screenshots/tab.png"]);
  });
});

describe("size and depth", () => {
  it("survives deep nesting without recursion trouble", () => {
    const deep = `${">".repeat(5000)} deep`;
    expect(() => renderableMarkdown(deep)).not.toThrow();
    const nested = `${"- ".repeat(2000)}x`;
    expect(() => renderableMarkdown(nested)).not.toThrow();
    const emph = `${"*".repeat(3000)}x${"*".repeat(3000)}`;
    expect(() => renderableMarkdown(emph)).not.toThrow();
    let depth = 0;
    let b: MdBlock | undefined = renderableMarkdown(deep)[0];
    while (b?.t === "quote") { depth++; b = b.children[0]; }
    expect(depth).toBeLessThanOrEqual(MAX_DEPTH + 1);
  });

  it("parses what the parser is slow on in linear steps: nested markers, deep indents, long * runs", () => {
    // Work counted, not timed (steps.ts). Untamed, the first took 30 s and the third 5.6 s. Each is
    // parsed at a k-th of its size, then whole: tamed, the steps grow no faster than the text, where
    // untamed the nested markers and the indents take far more token reads (the ladder 7 times for
    // twice the lines) and the `*` runs, matched one pair at a time, move the event list about
    // k * k times (token reads do not see that: each name is read a few times). The parser is linear
    // on `- `, `_` and tabs even untamed; they stay, so a slower parse of them fails too. The ladder's
    // lines grow until MAX_INDENT, so it grows by 2, the others by 8. The large parse stops at its
    // budget, so a quadratic one fails at once.
    const floods: [(n: number) => string, number, number][] = [
      [(n) => "> - ".repeat(n), 5000, 8],
      [(n) => "- ".repeat(n), 10_000, 8],
      [(n) => `${"*".repeat(n)}x${"*".repeat(n)}`, 10_000, 8],
      [(n) => `${"_".repeat(n)}x`, 10_000, 8],
      [(n) => Array.from({ length: n }, (_, i) => `${" ".repeat(i * 2)}- x`).join("\n"), 140, 2],
      [(n) => `${"\t".repeat(n)}- x`, 5000, 8],
    ];
    for (const [of, size, k] of floods) {
      const small = of(size / k);
      const md = of(size);
      const name = md.slice(0, 20);
      const steps = parserSteps(() => renderableMarkdown(small)) * linearSteps(k);
      const moved = movedItems(() => { renderableMarkdown(small); }) * linearSteps(k);
      expect(steps, name).toBeGreaterThan(0);
      expect(parserSteps(() => renderableMarkdown(md), { compare: false, limit: steps }), name).toBeLessThanOrEqual(steps);
      expect(movedItems(() => { renderableMarkdown(md); }, moved), name).toBeLessThanOrEqual(moved);
    }
  });

  it("tames only what no real text writes", () => {
    const real = "# Title\n\n> quoted\n> - item\n\n1. one\n   - nested\n     - deeper\n\n***\n\n**bold** __too__\n\n    code";
    expect(tame(real)).toBe(real);
    expect(tame("> ".repeat(MAX_MARKERS + 5) + "x")).toBe("> ".repeat(MAX_MARKERS) + "x");
    expect(tame(`${" ".repeat(500)}x`)).toBe(`${" ".repeat(MAX_INDENT)}x`);
    expect(tame("*".repeat(100))).toBe("*".repeat(MAX_RUN));
  });

  it("reads at most MAX_MARKDOWN characters", () => {
    const long = "a".repeat(MAX_MARKDOWN * 3);
    expect(text(long)).toHaveLength(MAX_MARKDOWN);
  });

  it("draws nothing for a blank text or definitions only", () => {
    expect(renderableMarkdown("")).toEqual([]);
    expect(renderableMarkdown("   \n\n")).toEqual([]);
    expect(renderableMarkdown("[a]: https://papote.dev")).toEqual([]);
  });
});
