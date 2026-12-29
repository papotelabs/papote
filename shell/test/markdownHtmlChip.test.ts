// An HTML `<a>` with a plugin's link in a Markdown document whose view set `wikiLinks`
// (state/markdownHtml.ts's `link`, markdown.ts's `chipOf`): the same chip as `[words](file:x)`,
// labelled with the element's words, counted in the same MAX_WIKI_LINKS, never inside another
// link. Hostile addresses stay as refused as before: `javascript:`, `data:`, `vbscript:`, `blob:`
// and `file://`, however written (entities, case, whitespace, control characters).

import { describe, expect, it } from "vitest";
import { MAX_IMAGES, documentMarkdown, type MdBlock } from "../src/state/markdown";
import { MAX_WIKI_LINKS } from "../src/state/wikiLinks";

type Found = { t: string; href?: string; label?: string | null; value?: string };

/** Every node of `blocks` whose kind is in `kinds`, depth first, without recursion. */
function nodes(blocks: readonly MdBlock[], ...kinds: string[]): Found[] {
  const out: Found[] = [];
  const stack: unknown[] = [...blocks];
  while (stack.length > 0) {
    const n = stack.pop();
    if (Array.isArray(n)) stack.push(...(n as unknown[]));
    else if (typeof n === "object" && n !== null) {
      const t = (n as { t?: unknown }).t;
      if (typeof t === "string" && kinds.includes(t)) out.push(n as Found);
      stack.push(...Object.values(n as Record<string, unknown>));
    }
  }
  return out;
}

const chips = (text: string, wiki = true) => nodes(documentMarkdown(text, 0, wiki), "wiki");
const text = (blocks: readonly MdBlock[]) => nodes(blocks, "text").map((n) => n.value ?? "").join("");

describe("an HTML link to a plugin's address", () => {
  it("is the chip a Markdown link makes, labelled with its words", () => {
    expect(chips('See <a href="file:README.md">the <b>readme</b></a>.')).toEqual([{ t: "wiki", href: "file:README.md", label: "the readme" }]);
    expect(chips("See [the readme](file:README.md).")).toEqual([{ t: "wiki", href: "file:README.md", label: "the readme" }]);
    // No words: the chip reads its address, as `[](file:x)` does.
    expect(chips('<a href=" file:README.md "></a>')).toEqual([{ t: "wiki", href: "file:README.md", label: null }]);
  });

  it("stays a word where the view did not set wikiLinks", () => {
    const blocks = documentMarkdown('See <a href="file:README.md">the readme</a>.', 0, false);
    expect(nodes(blocks, "wiki", "link")).toEqual([]);
    expect(text(blocks)).toContain("the readme");
  });

  it("is never made inside another link", () => {
    expect(chips('<a href="https://example.com/"><a href="file:x.md">in</a></a>')).toEqual([]);
    expect(chips('[<a href="file:x.md">in</a>](https://example.com/)')).toEqual([]);
    expect(chips('<a href="https://example.com/">[in](file:x.md)</a>')).toEqual([]);
  });

  it("reads an image's alt text and a break as a space in its label, as a Markdown link does", () => {
    const guide = [{ t: "wiki", href: "file:x", label: "Read guide" }];
    expect(chips('<a href="file:x"><img src="badge.svg" alt="Read guide"></a>')).toEqual(guide);
    expect(chips('See <a href="file:x"><img src="https://example.com/b.svg" alt="Read guide"></a>.')).toEqual(guide);
    expect(chips("[![Read guide](badge.svg)](file:x)")).toEqual(guide);
    expect(chips('<a href="file:x">![Read guide](badge.svg)</a>')).toEqual(guide);
    expect(chips('<a href="file:x">Read<br>guide</a>')).toEqual(guide);
    expect(chips('<a href="file:x">Read<br/>\n<b>guide</b></a>')).toEqual(guide);
  });

  it("spends none of the allowance on the links among its words, which are refused", () => {
    const many = Array.from({ length: MAX_WIKI_LINKS - 1 }, (_, i) => `[[file:f${i}.md]]`).join(" ");
    const inner = '<a href="file:outer.md">[[file:in.md]] [in](file:md.md) <a href="file:inner.md">in</a></a>';
    const made = nodes(documentMarkdown(`${many}\n\n${inner}`, 0, true), "wiki");
    expect(made).toHaveLength(MAX_WIKI_LINKS);
    expect(made.filter((n) => /^file:(in|md|inner)\.md$/.test(n.href ?? ""))).toEqual([]);
    expect(made.some((n) => n.href === "file:outer.md" && n.label === "[[file:in.md]] in in")).toBe(true);
  });

  it("drops the images it holds harmlessly: the next one still loads, and past MAX_IMAGES all are placeholders", () => {
    const one = documentMarkdown('<a href="file:x"><img src="a.png" alt="A"></a>\n\n![b](b.png)', 0, true);
    expect(nodes(one, "fileImage", "picture").map((n) => n.t)).toEqual(["fileImage"]);
    const full = Array.from({ length: MAX_IMAGES }, () => '<a href="file:x"><img src="a.png" alt="A"></a>').join(" ");
    const after = documentMarkdown(`${full}\n\n![b](b.png)`, 0, true);
    expect(nodes(after, "fileImage", "webImage", "picture").map((n) => n.t)).toEqual(["picture"]);
  });

  it("is counted with the document's other links, past which it is its words", () => {
    const many = Array.from({ length: MAX_WIKI_LINKS }, (_, i) => `[[file:f${i}.md]]`).join(" ");
    const blocks = documentMarkdown(`${many}\n\n<a href="file:last.md">last words</a>`, 0, true);
    expect(nodes(blocks, "wiki")).toHaveLength(MAX_WIKI_LINKS);
    expect(nodes(blocks, "wiki").some((n) => n.href === "file:last.md")).toBe(false);
    expect(text(blocks)).toContain("last words");
  });
});

describe("a hostile HTML link", () => {
  const refused = [
    "javascript:alert(1)", "JavaScript:alert(1)", "&#106;avascript:alert(1)", "&#x6A;avascript:alert(1)", "java&Tab;script:alert(1)",
    "  javascript:alert(1)", "vbscript:msgbox(1)", "VBScript:x", "data:text/html,<b>x</b>", "DATA:x", "blob:https://example.com/x",
    "file:///etc/passwd", "FILE:///C:/Windows", "file://server/share", "file:\\\\server\\share", "&#102;ile:///etc/passwd",
    "file:a\u0001b", "file:a&#10;b",
  ];

  it("never carries a control character into a chip, as a Markdown link does not", () => {
    for (const href of ["file:a&#7;b", "file:a&#0;b", "file:a&#x7f;b"]) {
      const made = chips(`<a href="${href}">w</a>`).map((c) => c.href ?? "").join("");
      expect(made, href).not.toMatch(/\p{Cc}/u);
    }
  });

  it("keeps its words and makes no chip nor link, however its scheme is written", () => {
    for (const href of refused) {
      const blocks = documentMarkdown(`<a href="${href}">words</a>`, 0, true);
      expect(nodes(blocks, "wiki", "link"), href).toEqual([]);
      expect(text(blocks), href).toContain("words");
    }
  });

  it("refuses the same addresses as before when wikiLinks is off", () => {
    for (const href of refused) expect(nodes(documentMarkdown(`<a href="${href}">words</a>`, 0, false), "wiki", "link"), href).toEqual([]);
  });

  it("still opens an https link as a link, not a chip", () => {
    const blocks = documentMarkdown('<a href="https://example.com/">site</a>', 0, true);
    expect(nodes(blocks, "wiki")).toEqual([]);
    expect(nodes(blocks, "link")).toHaveLength(1);
  });
});
