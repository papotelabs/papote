// `ui-markdown`'s `wikiLinks` (state/wikiLinks.ts through documentMarkdown): which `[[…]]` become
// links, what stays text (code, a Markdown link's words, schemes no plugin owns), and the link
// the shell resolves for each. The chips are checked in the browser.

import { describe, expect, it } from "vitest";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { documentMarkdown, type MdBlock, type MdInline } from "../src/state/markdown";
import { MAX_WIKI_LINKS, pluginScheme, wikiHrefs, wikiLinkOf } from "../src/state/wikiLinks";

/** The `wiki` links of a document, as `href|label`, in order (repeats kept). */
function wikiOf(md: string): string[] {
  const out: string[] = [];
  const walkInline = (n: MdInline) => {
    if (n.t === "wiki") out.push(n.label === null ? n.href : `${n.href}|${n.label}`);
    if ("children" in n) n.children.forEach(walkInline);
  };
  const walk = (b: MdBlock) => {
    if (b.t === "p" || b.t === "heading") b.children.forEach(walkInline);
    else if (b.t === "quote") b.children.forEach(walk);
    else if (b.t === "list") b.items.forEach((i) => { i.blocks.forEach(walk); });
    else if (b.t === "table") [b.head, ...b.rows].forEach((row) => { row.forEach((cell) => { cell.forEach(walkInline); }); });
  };
  documentMarkdown(md, 0, true).forEach(walk);
  return out;
}

/** The text a paragraph shows, links as `<href>`. */
function shown(md: string, wiki = true): string {
  const first = documentMarkdown(md, 0, wiki)[0];
  if (first?.t !== "p") return "";
  return first.children.map((n) => (n.t === "text" ? n.value : n.t === "wiki" ? `<${n.href}>` : n.t === "code" ? `\`${n.value}\`` : "?")).join("");
}

describe("[[…]] links in a document", () => {
  it("makes a link of a target, keeping it as written", () => {
    expect(wikiOf("See [[Runner]] and [[ Getting started ]].")).toEqual(["Runner", "Getting started"]);
    expect(shown("See [[Runner]] now.")).toBe("See <Runner> now.");
  });

  it("keeps a label apart from the target", () => {
    expect(wikiOf("[[Runner|the runner]] and [[file:src/main.rs#16-17|the entry point]]")).toEqual([
      "Runner|the runner",
      "file:src/main.rs#16-17|the entry point",
    ]);
    // An empty label is no label.
    expect(wikiOf("[[Runner|]]")).toEqual(["Runner"]);
  });

  it("keeps a heading after `#` in the href", () => {
    expect(wikiOf("[[Configuration#restart_grace]] and [[Page#Heading|there]]")).toEqual([
      "Configuration#restart_grace",
      "Page#Heading|there",
    ]);
  });

  it("leaves code spans as written", () => {
    expect(wikiOf("Write `[[Page]]` for a link.")).toEqual([]);
    expect(shown("Write `[[Page]]` or [[Real]].")).toBe("Write `[[Page]]` or <Real>.");
    expect(wikiOf("Two ``[[a]] ` [[b]]`` ticks.")).toEqual([]);
  });

  it("leaves fenced and indented blocks as written", () => {
    expect(wikiOf("```\n[[Page]]\n```\n\n~~~~md\n[[Other]]\n~~~~\n\n    [[Indented]]\n\nAfter [[Real]].")).toEqual(["Real"]);
    // A fence runs to one of the same character at least as long.
    expect(wikiOf("````\n```\n[[Inside]]\n```\n````\n[[Out]]")).toEqual(["Out"]);
  });

  it("treats an unclosed backtick as text", () => {
    expect(wikiOf("A lone ` then [[Page]].")).toEqual(["Page"]);
  });

  it("finds links in headings, lists, quotes, tables and emphasis", () => {
    const md = "## See [[Heading link]]\n\n- [[In a list]]\n\n> [[In a quote]]\n\n| A |\n|---|\n| [[In a cell]] |\n\n*[[Emphasised]]*";
    expect(wikiOf(md)).toEqual(["Heading link", "In a list", "In a quote", "In a cell", "Emphasised"]);
  });

  it("makes no link inside a Markdown link's words", () => {
    expect(wikiOf("[see [[Page]]](https://example.com)")).toEqual([]);
  });

  it("leaves what is not a link as text", () => {
    for (const md of ["[[Git tab]", "[Git tab]", "[[]]", "[[ ]]", "[[a\nb]]", "[[a[b]]"]) expect(wikiOf(md), md).toEqual([]);
    // Web and core schemes are not a plugin's.
    expect(wikiOf("[[https://example.com]] [[mailto:a@b.c]] [[conversation:abc]]")).toEqual([]);
    expect(wikiOf(`[[${"x".repeat(2049)}]]`)).toEqual([]);
  });

  it("keeps the brackets as text without wikiLinks", () => {
    expect(shown("See [[Runner]].", false)).toBe("See [[Runner]].");
  });

  it("draws at most MAX_WIKI_LINKS links in a document", () => {
    const md = Array.from({ length: MAX_WIKI_LINKS + 5 }, (_, i) => `[[P${String(i)}]]`).join(" ");
    expect(wikiOf(md)).toHaveLength(MAX_WIKI_LINKS);
  });

  it("collects each href once, in order", () => {
    const tree = documentMarkdown("[[B]] [[A]]\n\n- [[B]]\n\n> [[C#x]]", 0, true);
    expect(wikiHrefs(tree)).toEqual(["B", "A", "C#x"]);
  });
});

describe("the link the shell resolves", () => {
  it("uses a plugin's scheme as written", () => {
    expect(wikiLinkOf("file:src/main.rs#16-17", "wiki")).toBe("file:src/main.rs#16-17");
    expect(wikiLinkOf("wiki:Runner", null)).toBe("wiki:Runner");
  });

  it("puts the hosting plugin's scheme before a target with none", () => {
    expect(wikiLinkOf("Configuration#restart_grace", "wiki")).toBe("wiki:Configuration#restart_grace");
    expect(wikiLinkOf("Runner", null)).toBeNull();
    expect(wikiLinkOf("https://example.com", "wiki")).toBeNull();
  });

  it("finds the first scheme the hosting plugin owns", () => {
    const view = (id: string, schemes: string[]) => ({ id, links: schemes.map((scheme) => ({ scheme, handler: "resolveLink" })) });
    const snapshot = { plugins: { wiki: view("wiki", ["wiki"]), files: view("files", ["file", "dir"]), dice: view("dice", []) } } as unknown as PluginsSnapshot;
    expect(pluginScheme(snapshot, "wiki")).toBe("wiki");
    expect(pluginScheme(snapshot, "files")).toBe("file");
    expect(pluginScheme(snapshot, "dice")).toBeNull();
    expect(pluginScheme(snapshot, "absent")).toBeNull();
    expect(pluginScheme(undefined, "wiki")).toBeNull();
  });
});
