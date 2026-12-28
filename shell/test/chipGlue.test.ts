// The punctuation written against a link chip (state/chipGlue.ts): what is taken off the texts
// beside a chip to be drawn with it. Whole words stay, and the text put back together reads as written.

import { describe, expect, it } from "vitest";
import { MAX_GLUE, glueChips, leadingPunctuation, trailingPunctuation, type Glued } from "../src/state/chipGlue";
import { splitLinks, type LinkSegment } from "../src/state/linkText";

type Link = Extract<LinkSegment, { t: "link" }>;
const isLink = (s: LinkSegment): s is Link => s.t === "link";
const glued = (text: string) => glueChips(splitLinks(text), isLink);

/** The segments as one line: a chip as `<link>`, a glued run in braces. */
function shown(nodes: readonly (LinkSegment | Glued<Link>)[]): string {
  return nodes.map((n) => {
    if (n.t === "text") return n.value;
    if (n.t === "link") return `<${n.link}>`;
    return `{${n.before}<${n.chip.link}>${n.after}}`;
  }).join("");
}

describe("the punctuation touching a chip", () => {
  it("is what a text ends or starts with, up to a space, a letter or a digit", () => {
    expect(trailingPunctuation("see (")).toBe("(");
    expect(trailingPunctuation("see ")).toBe("");
    expect(trailingPunctuation("as in \u00ab(")).toBe("\u00ab(");
    expect(trailingPunctuation("version2(")).toBe("(");
    expect(leadingPunctuation("). Then")).toBe(").");
    expect(leadingPunctuation(" and")).toBe("");
    expect(leadingPunctuation("s are")).toBe("");
    expect(leadingPunctuation("")).toBe("");
    expect(trailingPunctuation("")).toBe("");
  });

  it("is never a whole word, in any script", () => {
    expect(trailingPunctuation("voir\u00e9t\u00e9")).toBe("");
    expect(leadingPunctuation("\u00e9t\u00e9.")).toBe("");
    expect(leadingPunctuation("\u65e5\u672c")).toBe("");
    expect(trailingPunctuation("n\u00b02")).toBe("");
  });

  it("takes at most MAX_GLUE characters of a long run of symbols", () => {
    expect(trailingPunctuation(`a ${"-".repeat(40)}`)).toBe("-".repeat(MAX_GLUE));
    expect(leadingPunctuation(`${"=".repeat(40)} b`)).toBe("=".repeat(MAX_GLUE));
  });
});

describe("glueChips", () => {
  it("leaves a chip nothing touches as it is, and its texts whole", () => {
    expect(shown(glued("See [[file:a.rs]] and [[file:b.rs]] too"))).toBe("See <file:a.rs> and <file:b.rs> too");
  });

  it("draws what touches a chip with it: both sides, or the one that touches", () => {
    expect(shown(glued("See the page ([[wiki:Plan]]). Then go on."))).toBe("See the page {(<wiki:Plan>).} Then go on.");
    expect(shown(glued("Open [[file:a.rs]], then save."))).toBe("Open {<file:a.rs>,} then save.");
    expect(shown(glued("In \u201c[[file:a.rs]] is the entry"))).toBe("In {\u201c<file:a.rs>} is the entry");
  });

  it("never takes the word a bracket follows, nor the one after the chip", () => {
    expect(shown(glued("call(now)([[file:a.rs]])next"))).toBe("call(now{)(<file:a.rs>)}next");
  });

  it("gives the punctuation between two chips to the first, then what is left to the second", () => {
    expect(shown(glued("[[file:a.rs]]/[[file:b.rs]]"))).toBe("{<file:a.rs>/}<file:b.rs>");
    expect(shown(glued("[[file:a.rs]], ([[file:b.rs]])"))).toBe("{<file:a.rs>,} {(<file:b.rs>)}");
  });

  it("drops a text the chips took whole, and adds no character", () => {
    const text = "([[file:a.rs]])";
    const nodes = glued(text);
    expect(nodes).toHaveLength(1);
    expect(nodes[0]).toEqual({ t: "glued", before: "(", chip: { t: "link", link: "file:a.rs", label: null }, after: ")" });
    // Put back together, the characters around the chips are the ones written.
    const around = (list: readonly (LinkSegment | Glued<Link>)[]) => list.map((n) => (n.t === "text" ? n.value : n.t === "glued" ? `${n.before}\u0000${n.after}` : "\u0000")).join("");
    for (const written of ["a ([[file:a.rs]]). b", "[[file:a.rs]]!?", "x:[[file:a.rs]]", "\u00ab[[file:a.rs]]\u00bb, [[file:b.rs]]\u2026"]) {
      expect(around(glued(written)), written).toBe(around(splitLinks(written)));
    }
  });

  it("answers the same list when it holds no chip, and does not change the one it was given", () => {
    const plain = splitLinks("No link here (none).");
    expect(glueChips(plain, isLink)).toBe(plain);
    const given = splitLinks("([[file:a.rs]]).");
    const copy = structuredClone(given);
    glueChips(given, isLink);
    expect(given).toEqual(copy);
  });

  it("passes other nodes through, and takes nothing from a node that is not a text", () => {
    type Node = { t: "text"; value: string } | { t: "code"; value: string } | { t: "wiki"; href: string };
    const isWiki = (n: Node): n is Extract<Node, { t: "wiki" }> => n.t === "wiki";
    const nodes: Node[] = [{ t: "code", value: "x(" }, { t: "wiki", href: "a" }, { t: "code", value: ")" }, { t: "text", value: "(" }, { t: "wiki", href: "b" }];
    expect(glueChips(nodes, isWiki)).toEqual([
      { t: "code", value: "x(" }, { t: "wiki", href: "a" }, { t: "code", value: ")" },
      { t: "glued", before: "(", chip: { t: "wiki", href: "b" }, after: "" },
    ]);
  });
});
