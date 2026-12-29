// The parser's guard against HTML openers it reads to the end of their text (state/markdownGuard.ts's
// htmlTextOnce): that every tree reads as the parser's own makes it, on the cases an earlier guard
// got wrong and on a few hundred generated mixes, and that every parse path uses it.

import { describe, expect, it } from "vitest";
import { fromMarkdown } from "mdast-util-from-markdown";
import { gfmFromMarkdown } from "mdast-util-gfm";
import { gfm } from "micromark-extension-gfm";
import { documentMarkdown, type MdBlock } from "../src/state/markdown";
import { htmlTextOnce } from "../src/state/markdownGuard";
import { parseJob, type MarkdownJob } from "../src/state/markdownJob";
import type { MarkdownStream } from "../src/state/markdownTail";
import { inlinesOf, shownText } from "./markdownWalk";
import { parsedChars } from "./steps";

const plain = (text: string) => fromMarkdown(text, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] });
const guarded = (text: string) => fromMarkdown(text, { extensions: [gfm(), htmlTextOnce], mdastExtensions: [gfmFromMarkdown()] });
/** Twenty openers of each kind never ended, enough for the guard to refuse all but the first. */
const FLOOD = ["<!--", "<?", "<!a", "<![CDATA["].map((unit) => unit.repeat(20)).join(" ");
const codes = (blocks: readonly MdBlock[]): string[] =>
  [...blocks.flatMap((b) => (b.t === "pre" ? [b.value] : [])), ...inlinesOf(blocks).flatMap((n) => (n.t === "code" ? [n.value] : []))];

describe("htmlTextOnce", () => {
  it("reads the texts an earlier guard changed as the parser does with no guard", () => {
    const cases: [string, (blocks: MdBlock[]) => void][] = [
      // A text holding U+FE64: code spans and fenced code keep their `<`.
      [`\uFE64 x ${"`<?php` ".repeat(20)}\n\n\`\`\`\n${FLOOD}\n\`\`\``, (blocks) => {
        expect(codes(blocks)).toEqual([FLOOD, ...Array.from({ length: 20 }, () => "<?php")]);
      }],
      // Openers in code spans hide no later comment.
      [`x ${"`<!--` ".repeat(20)}<!-- hidden --> y`, (blocks) => { expect(shownText(blocks)).not.toContain("hidden"); }],
      [`x ${"`<!--` ".repeat(20)}\n<!-- hidden -->`, (blocks) => { expect(shownText(blocks)).not.toContain("hidden"); }],
      // A comment after `2. ` in an ordered list, or in a quote after a tab, stays hidden.
      [`1. x ${FLOOD}\n2. <!-- hidden -->`, (blocks) => { expect(shownText(blocks)).not.toContain("hidden"); }],
      [`x ${FLOOD}\n>\t<!-- hidden -->`, (blocks) => { expect(shownText(blocks)).not.toContain("hidden"); }],
      // A U+FE64 written as a reference stays itself.
      [`x ${FLOOD} &#xfe64;!-- y`, (blocks) => { expect(shownText(blocks)).toContain("\uFE64!-- y"); }],
    ];
    for (const [text, check] of cases) {
      expect(guarded(text), text).toEqual(plain(text));
      check(documentMarkdown(text));
    }
  });

  it("makes the parser's own tree from a few hundred mixes of openers, ends, code, quotes, lists and links", () => {
    const openers = ["<!--", "<?", "<!a", "<![CDATA["];
    const others = [
      "<!-->", "<!--->", "<?>", "<!", "<![CDATA", "<!-",
      "-->", "--", "?>", "?", ">", "]]>", "]]", "]", "`", "``", "\\", "\\<", "*", "_", "[a]", "[", "](/u)", "(", ")",
      "\n", "\n", "\n\n", "\r\n", "\n> ", "\n>\t", "\n- ", "\n1. ", "\n2. ", "\n    ", "\n[a]: /u\n", "\n[b]: <!--\n",
      "<a b=\"", "\"", "<b>", "&#x3c;", "&lt;", " x ", "word", "\t", "www.a.com", "<https://a.b>",
    ];
    // A fixed seed (mulberry32), so a failure reads the same each run.
    let seed = 0x5eed;
    const random = (): number => {
      seed = (seed + 0x6d2b79f5) | 0;
      let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
    const pick = (from: readonly string[]): string => from[Math.floor(random() * from.length)] ?? "";
    let shortcuts = 0;
    for (let run = 0; run < 400; run++) {
      const length = 4 + Math.floor(random() * 40);
      // Words first: an opener that starts the text starts an HTML block, read once to its end.
      const text = `x ${Array.from({ length }, () => pick(random() < 0.4 ? openers : others)).join("")}`;
      expect(guarded(text), JSON.stringify(text)).toEqual(plain(text));
      if (parsedChars(() => { guarded(text); }) < parsedChars(() => { plain(text); })) shortcuts += 1;
    }
    // A third of the mixes (132) reach the shortcut, or the comparison would prove nothing.
    expect(shortcuts).toBeGreaterThan(100);
  }, 60_000);

  it("guards every parse: store pages, documents, replies, the worker's jobs and a streaming reply's tail", () => {
    // Characters the parser reads (steps.ts): the guard reads each about ten times, the parser
    // alone some thousand times for 8,000 of them.
    const text = `x ${"<!--".repeat(2000)}`;
    const jobs: MarkdownJob[] = [
      { kind: "store", text, aboutImages: [] },
      { kind: "document", text, headingOffset: 0, wikiLinks: true },
      { kind: "message", text },
    ];
    for (const job of jobs) expect(parsedChars(() => { parseJob(job); }), job.kind).toBeLessThan(30 * text.length);
    const stream: MarkdownStream = { tree: null };
    const head = "para\n\n".repeat(50);
    parseJob({ kind: "message", text: head }, stream);
    expect(stream.tree).not.toBeNull();
    expect(parsedChars(() => { parseJob({ kind: "message", text: head + text }, stream); })).toBeLessThan(30 * text.length);
  });
});
