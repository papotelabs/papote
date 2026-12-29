import { describe, expect, it } from "vitest";
import { hasHint, readAddress } from "../views/address.ts";
import { DEFAULT_MODE, fallbackMode, isMarkdown, linkTarget, modeFor, ModeMemory } from "../views/markdown.ts";

describe("Markdown files", () => {
  it("are .md and .markdown, without case", () => {
    expect(["README.md", "docs/a.MD", "b.Markdown"].map(isMarkdown)).toEqual([true, true, true]);
    expect(["a.mdx", "md", ".md", "docs.md/a.txt", "a.md.txt"].map(isMarkdown)).toEqual([false, false, false, false, false]);
  });

  it("open in the address's view, Text for lines or find, else as remembered, else Rendered", () => {
    expect(DEFAULT_MODE).toBe("rendered");
    expect(modeFor({}, undefined)).toBe("rendered");
    expect(modeFor({}, "text")).toBe("text");
    expect(modeFor({ view: "rendered" }, "text")).toBe("rendered");
    expect(modeFor({ line: { from: 3, to: 3 } }, "rendered")).toBe("text");
    expect(modeFor({ find: "x" }, undefined)).toBe("text");
    expect(modeFor({ view: "rendered", line: { from: 1, to: 1 } }, undefined)).toBe("rendered");
  });

  it("fall back to Text while empty, as an SVG or a text sent does, and to Rendered otherwise", () => {
    expect([fallbackMode(false, false), fallbackMode(false, true), fallbackMode(true, false)]).toEqual(["rendered", "text", "text"]);
    expect(modeFor({}, "rendered", fallbackMode(false, true))).toBe("rendered");
  });

  it("keep their modes for the session, and across a rename or move", () => {
    const m = new ModeMemory();
    m.set("docs/a.md", "text");
    m.set("docs/sub/b.md", "rendered");
    m.set("docsx/c.md", "text");
    m.moved("docs", "guide");
    expect([m.get("guide/a.md"), m.get("guide/sub/b.md"), m.get("docs/a.md"), m.get("docsx/c.md")]).toEqual(["text", "rendered", undefined, "text"]);
  });

  it("take the view hint from the address, as a one-off hint", () => {
    const a = readAddress({ path: ["README.md"], query: { view: "text" } });
    expect(a).toEqual({ path: "README.md", view: "text" });
    expect(hasHint(a)).toBe(true);
    expect(readAddress({ path: ["README.md"], query: { view: "html" } })).toEqual({ path: "README.md" });
  });

  it("follow a link only to a workspace path", () => {
    expect(linkTarget({ href: "b.md#x", path: "docs/b.md", anchor: "x" })).toEqual({ kind: "path", path: "docs/b.md", anchor: "x" });
    expect(linkTarget({ href: "src/", path: "src" })).toEqual({ kind: "path", path: "src" });
    expect(linkTarget({ href: "#nowhere", anchor: "nowhere" })).toEqual({ kind: "none" });
    expect(linkTarget(null)).toEqual({ kind: "none" });
  });
});
