// A code block's source as written (state/markdownSource.ts, through markdown.ts): the parser's
// safeguards (`tame`) shorten what only a hostile text writes before the parser reads it, and a
// code block is where such a line is real (a ruler of underscores, a deep indentation). The block
// keeps its parsed `value`, which is drawn, and carries `source`, the lines as written, only when
// they differ.

import { describe, expect, it } from "vitest";
import { MAX_INDENT, MAX_MARKERS, MAX_RUN, documentMarkdown, messageMarkdown, renderableMarkdown, type MdBlock } from "../src/state/markdown";
import { MAX_STRAY_CLOSERS } from "../src/state/markdownGuard";
import { codeSource, sourceLines } from "../src/state/markdownSource";

type Pre = Extract<MdBlock, { t: "pre" }>;

/** Every code block of a tree, in order, inside lists and quotes too. */
function pres(blocks: MdBlock[]): Pre[] {
  return blocks.flatMap((b): Pre[] => {
    if (b.t === "pre") return [b];
    if (b.t === "quote") return pres(b.children);
    if (b.t === "list") return b.items.flatMap((item) => pres(item.blocks));
    return [];
  });
}
const only = (blocks: MdBlock[]): Pre => {
  const found = pres(blocks);
  expect(found).toHaveLength(1);
  return found[0] as Pre;
};

const RULER = "_".repeat(MAX_RUN + 1);

describe("a code block's source", () => {
  it("is not carried when the safeguards changed nothing of it", () => {
    expect(messageMarkdown("```sh\npnpm install\n```")).toEqual([{ t: "pre", value: "pnpm install", lang: "sh" }]);
    // A run cut in a paragraph leaves the code block beside it as parsed.
    expect(only(messageMarkdown(`${"*".repeat(40)}\n\n\`\`\`\ncode\n\`\`\``))).toEqual({ t: "pre", value: "code", lang: null });
  });

  it("keeps a run of 25 underscores the parser read as 24", () => {
    const block = only(messageMarkdown(`\`\`\`\n${RULER}\n\`\`\``));
    expect(block.value).toBe("_".repeat(MAX_RUN));
    expect(block.source).toBe(RULER);
  });

  it("keeps every line of the block, the untouched ones too", () => {
    const stars = "*".repeat(60);
    const block = only(documentMarkdown(`# T\n\n\`\`\`py\na = 1\n\nline = "${stars}"\n  b = 2\n\`\`\`\n\nafter`));
    expect(block.value).toBe(`a = 1\n\nline = "${"*".repeat(MAX_RUN)}"\n  b = 2`);
    expect(block.source).toBe(`a = 1\n\nline = "${stars}"\n  b = 2`);
  });

  it("leaves out what the list or the quote around the block took from each line", () => {
    const inList = only(messageMarkdown(`- item\n\n  \`\`\`\n  ${RULER} x\n    two\n  \`\`\`\n`));
    expect(inList.source).toBe(`${RULER} x\n  two`);
    const inQuote = only(messageMarkdown(`> \`\`\`\n> ${RULER}\n> b\n> \`\`\``));
    expect(inQuote.source).toBe(`${RULER}\nb`);
  });

  it("keeps an indented block's lines, and a fence that is never closed", () => {
    expect(only(messageMarkdown(`text\n\n    ${RULER}\n\n    b\n\nmore`)).source).toBe(`${RULER}\n\nb`);
    expect(only(messageMarkdown(`\`\`\`\na\n${RULER}`)).source).toBe(`a\n${RULER}`);
    expect(only(messageMarkdown(`\`\`\`\na\n${RULER}\n`)).source).toBe(`a\n${RULER}`);
  });

  it("keeps an indentation, markers and brackets past the parser's caps", () => {
    const deep = `${" ".repeat(MAX_INDENT + 20)}deep`;
    const indented = only(messageMarkdown(`\`\`\`\n${deep}\n\`\`\``));
    expect(indented.value).toBe(`${" ".repeat(MAX_INDENT)}deep`);
    expect(indented.source).toBe(deep);

    const marks = `${"- ".repeat(MAX_MARKERS + 3)}x`;
    const marked = only(messageMarkdown(`\`\`\`\n${marks}\n\`\`\``));
    expect(marked.value).toBe(`${"- ".repeat(MAX_MARKERS)}x`);
    expect(marked.source).toBe(marks);

    const closers = Array.from({ length: MAX_STRAY_CLOSERS + 5 }, () => "]").join("\n");
    const closed = only(messageMarkdown(`\`\`\`\n${closers}\n\`\`\``));
    expect(closed.value).toContain("\\]");
    expect(closed.source).toBe(closers);
  });

  it("keeps the line breaks of the block as parsed", () => {
    const block = only(messageMarkdown(`\`\`\`\r\n${RULER}\r\nb\r\n\`\`\`\r\n`));
    expect(block.value).toContain("_".repeat(MAX_RUN));
    expect(block.source).toBe(block.value.replace("_".repeat(MAX_RUN), RULER));
  });

  it("is carried by a store page's and a document's blocks alike, up to the text's cut", () => {
    expect(only(renderableMarkdown(`\`\`\`\n${RULER}\n\`\`\``)).source).toBe(RULER);
    expect(only(documentMarkdown(`\`\`\`\n${RULER}\n\`\`\``, 2, true, "docs/a.md")).source).toBe(RULER);
  });
});

describe("codeSource", () => {
  it("reads nothing when taming changed nothing or moved a line", () => {
    expect(sourceLines("a\nb", "a\nb")).toBeNull();
    expect(sourceLines("a\nb", "a")).toBeNull();
    expect(sourceLines("a\r\nb\rc", "x\r\nb\rc")).toEqual({ written: ["a", "b", "c"], tamed: ["x", "b", "c"] });
  });

  it("leaves a line as parsed when it is not the end of its tamed line, and an empty block alone", () => {
    const lines = { written: ["```", `\t${RULER}`, "```"], tamed: ["```", `\t${"_".repeat(MAX_RUN)}`, "```"] };
    expect(codeSource(`  ${"_".repeat(MAX_RUN)}`, 1, 3, lines)).toBeUndefined();
    expect(codeSource("", 1, 3, lines)).toBeUndefined();
    expect(codeSource("_".repeat(MAX_RUN), 1, 3, lines)).toBe(RULER);
  });
});
