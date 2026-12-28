// Streaming a reply with one MarkdownStream must give, at every step, exactly the blocks of a
// full parse of the same prefix (state/markdownTail.ts).

import { describe, expect, it } from "vitest";
import { MAX_IMAGES, messageMarkdown } from "../src/state/markdown";
import type { MarkdownStream } from "../src/state/markdownTail";
import { MAX_WIKI_LINKS } from "../src/state/wikiLinks";

const lines = (...l: string[]): string => l.join("\n");
const repeated = (n: number, make: (i: number) => string, sep = "\n\n"): string => Array.from({ length: n }, (_, i) => make(i)).join(sep);

const DOCUMENTS: Record<string, string> = {
  "backtick fence with blank lines": lines("intro", "", "```ts", "a", "", "", "b", "```", "", "after"),
  "tilde fence with blank lines": lines("intro", "", "~~~", "a", "", "b", "~~~", "", "after"),
  "fence closing late": lines("a", "", "```", "x", "", "y", "", "z", "```", "", "end"),
  "fence in a list item": lines("- item", "", "  ```", "  code", "", "  more", "  ```", "", "- next", "", "para"),
  "tight and loose lists": lines("- a", "- b", "", "- c", "", "text", "", "* x", "* y", "", "+ p", "", "+ q"),
  "list continued after a blank line": lines("- a", "", "- b", "", "", "- c", "", "para", "", "- d"),
  "ordered list one digit at a time": lines("para", "", "1", "", "1. a", "2. b", "", "10. c", "", "11. d"),
  "nested lists": lines("- a", "  - b", "    - c", "", "  - d", "", "- e", "", "1. x", "   1. y", "", "text"),
  "paragraph after a list": lines("- a", "- b", "", "paragraph", "", "- c", "continued", "", "end"),
  tables: lines("| a | b |", "| - | - |", "| 1 | 2 |", "", "| c | d |", "| - | - |", "", "| 3 | 4 |", "", "x | y", "--|--", "1 | 2"),
  "table header before delimiter": lines("para", "", "| h1 | h2 |", "| --- | --- |", "| 1 | 2 |", "", "text"),
  "block quotes": lines("> a", "", "> b", "lazy", "", "> c", "> > d", "", "e", "", ">", "> f"),
  "html blocks": lines("<div>", "a", "", "b", "</div>", "", "<!-- comment", "", "still", "-->", "", "<pre>", "x", "", "y", "</pre>", "", "<script>", "a", "", "b", "</script>", "", "end"),
  "reference link with a later definition": lines("see [x] and [y][ref]", "", "more [x]", "", "[x]: https://a.example", "", "[ref]: https://b.example", "", "[x] again"),
  footnotes: lines("a[^1]", "", "b[^2]", "", "[^1]: one", "", "    more of one", "", "[^2]: two", "", "end[^1]"),
  "setext headings": lines("Title", "===", "", "Sub", "---", "", "para", "", "---", "", "para", "", "x", "", "==="),
  "indented code after a blank line": lines("para", "", "    code", "", "    more", "", "text", "", "\tcode", "", "end"),
  "thematic breaks": lines("a", "", "***", "", "---", "", "___", "", "b", "- - -", "", "c"),
  "duplicate headings": repeated(8, (i) => `${"#".repeat((i % 3) + 1)} Same title\n\ntext ${i}`),
  "CRLF line endings": lines("a", "", "```", "x", "", "y", "```", "", "- l", "", "- m", "", "z").replace(/\n/g, "\r\n"),
  "lone CR line endings": lines("a", "", "# h", "", "- l", "", "- m", "", "z").replace(/\n/g, "\r"),
  tabs: "a\n\t\nb\n\n\tcode\n\n- x\n\t- y\n\n\t\nz\n\n>\ta\n\n\t\t",
  "hostile: deep quotes and lists": `${"> ".repeat(30)}deep\n\n${"- ".repeat(20)}x\n\n${"*".repeat(40)}x${"*".repeat(40)}\n\n${"_".repeat(40)}x`,
  "hostile: markup and schemes": [
    "<script>alert(1)</script>\n\nhi <img src=x onerror=alert(1)>",
    '<a href="javascript:alert(1)">x</a>',
    ...["javascript:alert(1)", "&#106;avascript:alert(1)"].map((h) => `[x](${h})\n\n![i](${h})\n\n<${h}>`),
    "[x][a]\n\n[a]: javascript:alert(1)\n\n[y]: https://good.dev",
    "constructor __proto__ toString\n\n# constructor\n\n# constructor",
  ].join("\n\n"),
};

/** Blocks of every kind, joined by one line break and, between pairs, a blank line, in the given ending. */
const BLOCKS = ["para", "# heading", "***", "- item", "```\ncode\n```", "> quote", "| a | b |\n| - | - |\n| 1 | 2 |", "para"];
for (const [label, ending] of [["CRLF", "\r\n"], ["lone CR", "\r"]] as const) {
  DOCUMENTS[`${label}: single break between blocks`] = BLOCKS.join("\n").replace(/\n/g, ending);
  DOCUMENTS[`${label}: single break, then blank lines`] = BLOCKS.join("\n\n").replace(/\n/g, ending);
  DOCUMENTS[`${label}: a block marker still growing after a paragraph`] = ["a\n***b", "a\n#x", "a\n***b\n\nz\n#x"].join("\n\n").replace(/\n/g, ending);
}
DOCUMENTS["CRLF: a paragraph then a growing thematic break"] = "a\r\n***b";
DOCUMENTS["CRLF: a paragraph then a growing heading"] = "a\r\n#x";

function stream(text: string, size: number): void {
  const holder: MarkdownStream = { tree: null };
  for (let end = size; ; end += size) {
    const prefix = text.slice(0, Math.min(end, text.length));
    expect(messageMarkdown(prefix, holder), JSON.stringify(prefix.slice(-60))).toEqual(messageMarkdown(prefix));
    if (end >= text.length) return;
  }
}

describe("a streamed reply equals a full parse at every step", () => {
  for (const [name, text] of Object.entries(DOCUMENTS)) {
    for (const size of [1, 7, 13, 50]) {
      it(`${name}, ${size} character(s) at a time`, () => {
        stream(text, size);
      }, 20_000);
    }
  }

  for (const size of [13, 50]) {
    it(`images past their cap, ${size} characters at a time`, () => {
      stream(repeated(MAX_IMAGES + 6, (i) => `![a](p${i}.png)`), size);
    }, 20_000);
  }

  // Past 1,000 links the text is about 10 KiB: parsing it whole at each character would take minutes.
  for (const size of [400, 1500]) {
    it(`wiki links past their cap, ${size} characters at a time`, () => {
      const paragraphs = repeated((MAX_WIKI_LINKS + 40) / 10, (p) => repeated(10, (k) => `[[file:f${p}-${k}]]`, " "));
      stream(paragraphs, size);
    }, 20_000);
  }

  it("falls back when the text is replaced rather than extended", () => {
    const holder: MarkdownStream = { tree: null };
    const first = "one\n\ntwo\n\nthree";
    const second = "uno\n\ndos\n\ntres\n\ncuatro";
    expect(messageMarkdown(first, holder)).toEqual(messageMarkdown(first));
    expect(messageMarkdown(second, holder)).toEqual(messageMarkdown(second));
    expect(messageMarkdown(first.slice(0, 7), holder)).toEqual(messageMarkdown(first.slice(0, 7)));
    expect(messageMarkdown("", holder)).toEqual([]);
  });
});
