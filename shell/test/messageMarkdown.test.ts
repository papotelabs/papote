// An agent's reply as Markdown (messageMarkdown): its blocks, its web links, and the links of a
// plugin's scheme as chips (`wiki` nodes), both `[[…]]` and `[words](…)`.

import { describe, expect, it } from "vitest";
import { messageMarkdown, type MdInline } from "../src/state/markdown";
import { MAX_WIKI_LINKS } from "../src/state/wikiLinks";

const firstInlines = (md: string): MdInline[] => {
  const b = messageMarkdown(md)[0];
  return b?.t === "p" ? b.children : [];
};

describe("messageMarkdown", () => {
  it("draws the blocks of a reply", () => {
    const blocks = messageMarkdown("# Title\n\nSome **bold** text.\n\n- one\n- two\n\n```ts\nlet a = 1;\n```");
    expect(blocks.map((b) => b.t)).toEqual(["heading", "p", "list", "pre"]);
  });

  it("keeps an https link and drops a relative one to its words", () => {
    expect(firstInlines("[site](https://example.com) and [doc](docs/a.md)")).toEqual([
      { t: "link", kind: "external", href: "https://example.com/", title: null, children: [{ t: "text", value: "site" }] },
      { t: "text", value: " and doc" },
    ]);
  });

  it("makes a chip of a plugin's link, in either form", () => {
    expect(firstInlines("See [the entry](file:src/main.rs) or [[file:src/lib.rs|lib]].")).toEqual([
      { t: "text", value: "See " },
      { t: "wiki", href: "file:src/main.rs", label: "the entry" },
      { t: "text", value: " or " },
      { t: "wiki", href: "file:src/lib.rs", label: "lib" },
      { t: "text", value: "." },
    ]);
  });

  it("leaves links in code as text", () => {
    expect(firstInlines("`[[file:a.rs]]`")).toEqual([{ t: "code", value: "[[file:a.rs]]" }]);
  });

  it("does not make a chip of a scheme no plugin owns", () => {
    expect(firstInlines("[x](mailto:a@b.c)")).toEqual([{ t: "text", value: "x" }]);
  });
});

/** Every inline of a reply's tree, depth first. */
function allInlines(md: string): MdInline[] {
  const out: MdInline[] = [];
  const walk = (n: MdInline) => {
    out.push(n);
    if (n.t === "strong" || n.t === "em" || n.t === "del" || n.t === "link") n.children.forEach(walk);
  };
  for (const b of messageMarkdown(md)) if (b.t === "p") b.children.forEach(walk);
  return out;
}

describe("messageMarkdown, against a hostile reply", () => {
  it("never makes a chip or a link of a scheme the browser runs or inlines", () => {
    for (const href of ["javascript:alert(1)", "JaVaScRiPt:alert(1)", "data:text/html,<b>x</b>", "vbscript:msgbox(1)", "blob:https://x/1"]) {
      for (const md of [`[x](${href})`, `[[${href}|x]]`, `[x][r]\n\n[r]: ${href}`]) {
        const made = allInlines(md);
        expect(made.filter((n) => n.t === "wiki" || n.t === "link"), md).toEqual([]);
        expect(made.map((n) => (n.t === "text" ? n.value : "")).join(""), md).toContain("x");
      }
    }
  });

  it("counts [words](scheme:x) chips against the reply's allowance of links", () => {
    const md = Array.from({ length: MAX_WIKI_LINKS + 5 }, (_, i) => `[a${String(i)}](file:f${String(i)})`).join(" ");
    const chips = allInlines(md).filter((n) => n.t === "wiki");
    expect(chips).toHaveLength(MAX_WIKI_LINKS);
    expect(allInlines(`${md} [[file:last]]`).filter((n) => n.t === "wiki")).toHaveLength(MAX_WIKI_LINKS);
  });
});
