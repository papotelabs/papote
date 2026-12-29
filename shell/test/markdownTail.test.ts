// parseTree (state/markdownTail.ts): each re-parse of a streaming text parses only its tail.
// The cost is counted in characters handed to the parser, never timed.

import { fromMarkdown } from "mdast-util-from-markdown";
import { gfmFromMarkdown } from "mdast-util-gfm";
import { gfm } from "micromark-extension-gfm";
import type { Root } from "mdast";
import { describe, expect, it } from "vitest";
import { parseTree, type MarkdownTree } from "../src/state/markdownTail";

const parseWhole = (text: string): Root => fromMarkdown(text, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] });

function counting(): { parse: (text: string) => Root; parsed: () => number; reset: () => void } {
  let total = 0;
  return {
    parse: (text) => {
      total += text.length;
      return parseWhole(text);
    },
    parsed: () => total,
    reset: () => {
      total = 0;
    },
  };
}

function reply(): string {
  return Array.from({ length: 60 }, (_, i) => {
    if (i % 3 === 0) return `# Heading ${i}`;
    if (i % 3 === 1) return `Paragraph ${i} with **bold** text and \`code\`, long enough to span a few dozen characters.`;
    return `\`\`\`ts\nconst x${i} = ${i};\n\`\`\``;
  }).join("\n\n");
}

describe("parseTree", () => {
  it("parses a streamed reply in a linear number of characters", () => {
    const text = reply();
    const counter = counting();
    let tree: MarkdownTree | null = null;
    for (let end = 40; ; end += 40) {
      tree = parseTree(text.slice(0, Math.min(end, text.length)), tree, counter.parse);
      if (end >= text.length) break;
    }
    expect(tree.root).toEqual(parseWhole(text));
    expect(counter.parsed()).toBeLessThan(text.length * 4);
  });

  it("parses the whole text without a previous tree, and when a `]:` is anywhere", () => {
    const counter = counting();
    const before = parseTree("a\n\nb\n\nc", null, counter.parse);
    expect(counter.parsed()).toBe(7);
    counter.reset();
    const text = "a\n\nb\n\nc [x]: d";
    parseTree(text, before, counter.parse);
    expect(counter.parsed()).toBe(text.length);
  });

  it("parses the whole text when the previous text held a definition the new one lost", () => {
    const previous = parseTree("[x][a]\n\n[a]: https://example.com", null, parseWhole);
    const text = "[x][a]\n\ntext";
    expect(parseTree(text, previous, parseWhole).root).toEqual(parseWhole(text));
  });

  it("reuses nothing before a list: a later item may continue it", () => {
    const counter = counting();
    const previous = parseTree("para\n\n- a\n\n- b", null, counter.parse);
    counter.reset();
    const text = "para\n\n- a\n\n- b\n\n- c";
    const next = parseTree(text, previous, counter.parse);
    expect(counter.parsed()).toBe(text.length - "para\n\n".length);
    expect(next.root).toEqual(parseWhole(text));
    expect(next.root.children.map((c) => c.type)).toEqual(["paragraph", "list"]);
  });

  it("reuses nothing before an indented code block: micromark reads what follows it differently", () => {
    const counter = counting();
    const previous = parseTree("a\n\n\tcode\n\n-", null, counter.parse);
    counter.reset();
    const text = "a\n\n\tcode\n\n- ";
    const next = parseTree(text, previous, counter.parse);
    expect(next.root).toEqual(parseWhole(text));
    expect(next.root.children.map((c) => c.type)).toEqual(["paragraph", "code", "paragraph"]);
  });

  it("parses the whole text when its start changed", () => {
    const counter = counting();
    const previous = parseTree("one\n\ntwo\n\nthree", null, counter.parse);
    counter.reset();
    const text = "uno\n\ntwo\n\nthree!";
    const next = parseTree(text, previous, counter.parse);
    expect(counter.parsed()).toBe(text.length);
    expect(next.root).toEqual(parseWhole(text));
  });

  it("gives the tail's nodes absolute positions", () => {
    const counter = counting();
    const head = "intro\n\n```ts\nfirst\n```\n\nmiddle\n\n";
    const previous = parseTree(`${head}\`\`\`ts\nsecond\n`, null, counter.parse);
    const text = `${head}\`\`\`ts\nsecond\n\`\`\`\n\nend`;
    const next = parseTree(text, previous, counter.parse);
    const whole = parseWhole(text);
    expect(counter.parsed()).toBeLessThan(2 * text.length);
    expect(next.root).toEqual(whole);
    const code = next.root.children[3];
    expect(code?.type).toBe("code");
    expect(code?.position).toEqual(whole.children[3]?.position);
    expect(code?.position?.start).toMatchObject({ line: 9, column: 1, offset: head.length });
  });

  it("does not change the previous tree", () => {
    const previous = parseTree("a\n\nb\n\nc", null, parseWhole);
    const snapshot = structuredClone(previous.root);
    parseTree("a\n\nb\n\nc\n\nd", previous, parseWhole);
    expect(previous.root).toEqual(snapshot);
  });
});
