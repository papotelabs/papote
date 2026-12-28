// tame's guard against HTML openers the Markdown parser reads to the paragraph's end
// (state/markdownGuard.ts's limitOpenHtml): which openers it masks, that the document reads the
// same (code spans, links and HTML as written), and that its own work is linear, counted in
// characters searched, not in time.

import { describe, expect, it } from "vitest";
import { documentMarkdown, renderableMarkdown, type MdBlock } from "../src/state/markdown";
import { HTML_MASK, MAX_NESTED_OPENERS, limitOpenHtml, unmaskHtml } from "../src/state/markdownGuard";
import { inlinesOf, linksOf, shownText } from "./markdownWalk";
import { searchedChars } from "./steps";

/** One opener of each kind the parser reads to its end: a comment, an instruction, a declaration, CDATA. */
const OPENERS = ["<!--", "<?", "<!a", "<![CDATA["];
const masks = (text: string): number => text.split(HTML_MASK).length - 1;
/** Ten items of a tight list, each a code span holding an instruction never ended: a PHP README's. */
const PHP_ITEMS = Array.from({ length: 10 }, (_, i) => `- \`<?php echo $a${String(i)};\``).join("\n");
/** The tree with no node's text or address changed: every inline's strings, in order. */
const strings = (blocks: readonly MdBlock[]): string => JSON.stringify(inlinesOf(blocks));

describe("limitOpenHtml", () => {
  it("leaves openers that end, stand alone, stay within the budget or start a line's block as they are", () => {
    for (const text of [
      "a <!-- c --> b <? x ?> <!DOCTYPE html> <![CDATA[ x ]]> <!-->",
      '<div align="center"><b>x</b></div>',
      "a < b > c, <-- not one, <!- nor this",
      "no HTML at all",
      "<!-- a --> ".repeat(5000),
      `x ${"<!--".repeat(MAX_NESTED_OPENERS + 1)}`,
      "\\<!--".repeat(1000),
      `x ${"<!--".repeat(MAX_NESTED_OPENERS + 1)}\n\n`.repeat(100),
      `x ${"<!--".repeat(MAX_NESTED_OPENERS + 1)}\r\n \t\r\n`.repeat(100),
      `x ${"<!--".repeat(MAX_NESTED_OPENERS + 1)}\r\r`.repeat(100),
      `x ${"<!--".repeat(MAX_NESTED_OPENERS)}${"\n<!-- a block -->".repeat(20)}`,
      `x ${"<!--".repeat(MAX_NESTED_OPENERS)}\n> - <!-- a block -->\n   <? another ?>\n1. <!x y>`,
    ]) {
      expect(limitOpenHtml(text), JSON.stringify(text.slice(0, 40))).toBe(text);
    }
  });

  it("masks each opener past the budget that starts inside an earlier one of its kind", () => {
    for (const unit of OPENERS) {
      const text = `x ${unit.repeat(1000)}`;
      const out = limitOpenHtml(text);
      expect(masks(out), unit).toBe(1000 - 1 - MAX_NESTED_OPENERS);
      expect(out.replaceAll(HTML_MASK, "<"), unit).toBe(text);
    }
    // Each kind keeps its first; the budget is the paragraph's, whatever their kinds.
    expect(masks(limitOpenHtml(`x ${OPENERS.join("").repeat(100)}`))).toBe(400 - OPENERS.length - MAX_NESTED_OPENERS);
    // A comment that ends only after the rest still holds them: they are inside it.
    expect(masks(limitOpenHtml(`x ${"<!--".repeat(100)} -->`))).toBe(100 - 1 - MAX_NESTED_OPENERS);
    // A line break is no new paragraph, nor is a backslash before it (a hard break).
    expect(masks(limitOpenHtml("x <?\n".repeat(100)))).toBe(100 - 1 - MAX_NESTED_OPENERS);
    expect(masks(limitOpenHtml("x <? \\\n".repeat(100)))).toBe(100 - 1 - MAX_NESTED_OPENERS);
    expect(masks(limitOpenHtml("x <? \\\r\n".repeat(100)))).toBe(100 - 1 - MAX_NESTED_OPENERS);
    // An opener that starts its line starts a block, which the parser reads once to its end.
    expect(masks(limitOpenHtml(`x ${"\n<?".repeat(100)}`))).toBe(0);
    // A line that starts `2. ` goes on the paragraph: its opener is read among the words.
    expect(masks(limitOpenHtml(`x ${"\n2. <!--".repeat(100)}`))).toBe(100 - 1 - MAX_NESTED_OPENERS);
    expect(masks(limitOpenHtml(`x ${"\n    <!--".repeat(100)}`))).toBe(100 - 1 - MAX_NESTED_OPENERS);
  });

  it("writes `&lt;` in a text that holds the mask already, and that text keeps its own", () => {
    const text = `${HTML_MASK} x ${"<!--".repeat(100)}`;
    const out = limitOpenHtml(text);
    expect(masks(out)).toBe(1);
    expect(out.split("&lt;")).toHaveLength(100 - 1 - MAX_NESTED_OPENERS + 1);
    expect(shownText(documentMarkdown(text))).toBe(text);
  });
});

describe("a document whose openers were masked", () => {
  it("reads the same: an opener past the budget is the text it was, or inside a comment as before", () => {
    for (const unit of OPENERS) {
      const text = `x ${unit.repeat(200)} y`;
      expect(shownText(documentMarkdown(text)), unit).toBe(text);
      expect(shownText(renderableMarkdown(text)), unit).toBe(text);
    }
    expect(shownText(documentMarkdown(`a <!--${" <!--".repeat(50)} --> b`))).toBe(shownText(documentMarkdown("a <!-- --> b")));
    // In an HTML block the first comment never ended takes the rest, as it did.
    expect(shownText(documentMarkdown(`<div>${"<!--".repeat(200)}</div>\n\nafter`))).toBe("after");
    // A code block keeps what was written, as drawn and as its source.
    const [pre] = documentMarkdown(`\`\`\`html\nx ${"<!--".repeat(50)}\n\`\`\``);
    expect(pre?.t === "pre" ? [pre.value, pre.source] : null).toEqual([`x ${"<!--".repeat(50)}`, undefined]);
  });

  it("shows code spans, a store page's HTML and links as written", () => {
    const masked = (text: string): string => {
      expect(masks(limitOpenHtml(text)), "the guard masks this text").toBeGreaterThan(0);
      return text;
    };
    const codes = inlinesOf(documentMarkdown(masked(PHP_ITEMS))).flatMap((n) => (n.t === "code" ? [n.value] : []));
    expect(codes).toEqual(Array.from({ length: 10 }, (_, i) => `<?php echo $a${String(i)};`));
    // A store page draws HTML as its text: a comment holding openers shows them as written.
    const comment = masked(`a <!--${" <!--".repeat(20)} --> b`);
    expect(shownText(renderableMarkdown(comment))).toBe(comment);
    // A link's address and title keep the `<` written in them: the same link as with no opener before it.
    const link = `[a](https://example.com/<!--q "t <!--")`;
    const after = masked(`x ${"<!--".repeat(20)} ${link}`);
    expect(linksOf(documentMarkdown(after))).toEqual(linksOf(documentMarkdown(`x ${link}`)));
    expect(linksOf(documentMarkdown(after))).toHaveLength(1);
    for (const read of [documentMarkdown, renderableMarkdown]) expect(strings(read(after))).not.toContain(HTML_MASK);
  });

  it("keeps a comment that starts a line or a list item after the budget a comment, not words", () => {
    for (const comment of ["<!-- hidden -->", "- <!-- hidden -->", "> <!-- hidden -->"]) {
      // Twenty code spans with an opener each, then the comment: within the span of the first.
      for (const text of [`x ${"`<!--` ".repeat(20)}\n${comment}`, `x \`<!--\`\n${comment}`]) {
        expect(shownText(documentMarkdown(text)), text).not.toContain("hidden");
        expect(shownText(documentMarkdown(text)), text).toContain("<!--");
      }
    }
  });

  it("writes every mask of a tree back, however deep, and none when the text held one", () => {
    const deep: { type: string; value: string; children: unknown[] } = { type: "root", value: HTML_MASK, children: [] };
    let at = deep;
    for (let i = 0; i < 100_000; i++) {
      const child = { type: "x", value: `${HTML_MASK}!--`, children: [] };
      at.children.push(child);
      at = child;
    }
    unmaskHtml(deep, "x", HTML_MASK);
    expect([deep.value, at.value, deep.type]).toEqual(["<", "<!--", "root"]);
    const kept = { type: "text", value: HTML_MASK };
    unmaskHtml(kept, HTML_MASK, HTML_MASK);
    expect(kept.value).toBe(HTML_MASK);
  });
});

describe("limitOpenHtml's work", () => {
  it("searches each character for each kind's end at most once, however many paragraphs leave openers open", () => {
    // Characters, not time: a search from each opener anew would cross the text once per
    // paragraph, about 5,000 times its length here.
    for (const text of [`x <!-- <? <!a <![CDATA[\n\n`.repeat(5000), "<!-- a --> <? b ?> ".repeat(5000), `${"x <!--\n\n".repeat(5000)}-->`]) {
      expect(searchedChars(() => limitOpenHtml(text)), text.slice(0, 20)).toBeLessThanOrEqual(OPENERS.length * text.length);
    }
  });
});
