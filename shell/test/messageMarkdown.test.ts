// An agent's reply as Markdown (messageMarkdown): its blocks, its web links, and the links of a
// plugin's scheme as chips (`wiki` nodes), both `[[…]]` and `[words](…)`.

import { describe, expect, it } from "vitest";
import { messageMarkdown, type MdInline } from "../src/state/markdown";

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
