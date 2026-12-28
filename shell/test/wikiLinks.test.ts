// `ui-markdown`'s `wikiLinks` (state/wikiLinks.ts through documentMarkdown): which `[[…]]` and
// which Markdown links to a plugin's scheme (`[words](file:x)`) become links, what stays text
// (code, a Markdown link's words, schemes no plugin owns), and the link the shell resolves for
// each. The chips are checked in the browser.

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

  it("makes a link of a Markdown link to a plugin's scheme, its words the label", () => {
    expect(wikiOf("[the entry](file:src/main.rs#16-17), [the plan](wiki:Plan#Scope) and [a mockup](mockup:home)")).toEqual([
      "file:src/main.rs#16-17|the entry",
      "wiki:Plan#Scope|the plan",
      "mockup:home|a mockup",
    ]);
    // A reference, an address in angle brackets, emphasised words, and a link in a table or a list.
    expect(wikiOf("[the entry][e] and <file:b.rs>\n\n[e]: file:a.rs")).toEqual(["file:a.rs|the entry", "file:b.rs|file:b.rs"]);
    expect(wikiOf("[**bold** `code`](file:a.rs)")).toEqual(["file:a.rs|bold code"]);
    expect(wikiOf("| A |\n|---|\n| [cell](file:c.rs) |\n\n- [item](file:d.rs)")).toEqual(["file:c.rs|cell", "file:d.rs|item"]);
    expect(shown("See [the entry](file:a.rs) now.")).toBe("See <file:a.rs> now.");
  });

  it("keeps a Markdown link to a plugin's scheme as its words without wikiLinks", () => {
    expect(shown("See [the entry](file:a.rs) and [the plan](wiki:Plan).", false)).toBe("See the entry and the plan.");
  });

  it("keeps the web's and the document's own links links, and a scheme no plugin may own its words", () => {
    const first = documentMarkdown("[web](https://example.com) [here](docs/a.md) [js](javascript:alert(1)) [d](data:text/html,x) [m](mailto:a@b.c) [p](papote:files)", 0, true)[0];
    const kinds = first?.t === "p" ? first.children.map((n) => (n.t === "link" ? n.kind : n.t === "text" ? n.value.trim() : n.t)) : [];
    expect(kinds.filter((k) => k !== "")).toEqual(["external", "local", "js d m p"]);
  });

  it("makes no chip among the words of a link a document's HTML holds", () => {
    expect(wikiOf('<a href="https://example.com">see [the entry](file:a.rs)</a> and [after](file:b.rs)')).toEqual(["file:b.rs|after"]);
  });

  it("counts both forms in the document's MAX_WIKI_LINKS, the rest staying words", () => {
    const md = Array.from({ length: MAX_WIKI_LINKS + 5 }, (_, i) => (i % 2 === 0 ? `[[P${String(i)}]]` : `[w${String(i)}](file:f${String(i)})`)).join(" ");
    expect(wikiOf(md)).toHaveLength(MAX_WIKI_LINKS);
    // The ones past the allowance are drawn as they were written.
    expect(shown(md).endsWith(`[[P${String(MAX_WIKI_LINKS + 4)}]]`)).toBe(true);
    const mostlyWords = Array.from({ length: MAX_WIKI_LINKS + 2 }, (_, i) => `[w${String(i)}](file:f${String(i)})`).join(" ");
    expect(wikiOf(mostlyWords)).toHaveLength(MAX_WIKI_LINKS);
    expect(shown(mostlyWords).endsWith(` w${String(MAX_WIKI_LINKS)} w${String(MAX_WIKI_LINKS + 1)}`)).toBe(true);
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
