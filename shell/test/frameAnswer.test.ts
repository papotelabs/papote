import { describe, expect, it } from "vitest";
import { MAX_PICTURE_DEPTH, MAX_PICTURE_NODES, pictureNode, pictureRecords, readFrameAnswer } from "../src/ui/lib/diagrams/frameAnswer";
import { ViewTree } from "../src/plugins/tree";

const tree = (root: unknown, extra: Record<string, unknown> = {}) => JSON.stringify({ papoteUi: 1, width: 960, root, ...extra });

describe("what a render frame may answer", () => {
  it("passes SVG text through, however it starts", () => {
    expect(readFrameAnswer("<svg/>")).toEqual({ kind: "svg", text: "<svg/>" });
    expect(readFrameAnswer("  \n<?xml version='1.0'?><svg/>").kind).toBe("svg");
  });

  it("reads a tree, clamps its width and numbers its nodes", () => {
    const a = readFrameAnswer(tree({ tag: "ui-stack", props: { gap: 2 }, children: ["Hello", { tag: "ui-button", props: { label: "Go" }, children: [] }] }, { width: 99999 }));
    expect(a.kind).toBe("ui");
    if (a.kind !== "ui") return;
    expect(a.width).toBe(2400);
    expect(a.node).toMatchObject({ kind: "element", tag: "ui-stack", props: { gap: 2 }, events: [] });
    expect(JSON.stringify(a.node)).toContain("\"data\":\"Hello\"");
    const narrow = readFrameAnswer(tree({ tag: "ui-text", props: {}, children: [] }, { width: 5 }));
    expect(narrow.kind === "ui" && narrow.width).toBe(240);
  });

  it("gives tabs and rail items a key and links a target that goes nowhere, and drops acting props", () => {
    const a = readFrameAnswer(tree({
      tag: "ui-tabs", props: { label: "T", keys: ["F2"], menu: "x" },
      children: [{ tag: "ui-tab", props: { label: "One" }, children: [] }, { tag: "ui-link", props: { href: "https://evil.example", route: "/x" }, children: ["l"] }],
    }));
    if (a.kind !== "ui" || a.node.kind !== "element") throw new Error("not a tree");
    expect(a.node.props).toEqual({ label: "T" });
    const [tab, link] = a.node.children;
    expect(tab?.kind === "element" && tab.props.key).toBe("p.0");
    expect(link?.kind === "element" && link.props).toEqual({ href: "#" });
  });

  it("refuses a component that loads, runs or opens over the page", () => {
    for (const tag of ["ui-slot", "ui-browser", "ui-terminal", "ui-capture", "ui-code-editor", "ui-log", "ui-menu", "ui-dialog", "ui-picture", "ui-nonsense"]) {
      expect(() => readFrameAnswer(tree({ tag, props: {}, children: [] })), tag).toThrow();
    }
  });

  it("refuses a tree too big or too deep", () => {
    const many = { tag: "ui-stack", props: {}, children: Array.from({ length: MAX_PICTURE_NODES }, () => ({ tag: "ui-divider", props: {}, children: [] })) };
    expect(() => pictureNode(many)).toThrow("components");
    let deep: unknown = { tag: "ui-divider", props: {}, children: [] };
    for (let i = 0; i <= MAX_PICTURE_DEPTH; i++) deep = { tag: "ui-stack", props: {}, children: [deep] };
    expect(() => pictureNode(deep)).toThrow("nested");
  });

  it("reads a hand-over, and refuses a bad one", () => {
    expect(readFrameAnswer(JSON.stringify({ papoteFence: 1, lang: "salt", source: "@startsalt\n@endsalt" }))).toEqual({ kind: "fence", lang: "salt", source: "@startsalt\n@endsalt" });
    expect(() => readFrameAnswer(JSON.stringify({ papoteFence: 1, lang: "not a lang", source: "x" }))).toThrow("language");
    expect(() => readFrameAnswer(JSON.stringify({ papoteFence: 1, lang: "salt" }))).toThrow("language");
  });

  it("refuses JSON that is neither", () => {
    expect(() => readFrameAnswer("{")).toThrow("neither");
    expect(() => readFrameAnswer("{\"x\":1}")).toThrow("neither");
    expect(() => readFrameAnswer(tree("just text"))).toThrow("root");
    expect(() => readFrameAnswer(tree({ props: {} }))).toThrow("no tag");
  });

  it("makes a tree the contract takes: the shell's own tree applies it with no refusal", () => {
    const a = readFrameAnswer(tree({
      tag: "ui-stack", props: { gap: 2, pad: 3 },
      children: [
        { tag: "ui-heading", props: { level: 2 }, children: ["Title"] },
        { tag: "ui-text-field", props: { label: "Name", value: "Ada" }, children: [] },
        { tag: "ui-table", props: { label: "T", columns: [{ label: "A" }] }, children: [{ tag: "ui-table-row", props: {}, children: [{ tag: "ui-text", props: {}, children: ["x"] }] }] },
      ],
    }));
    if (a.kind !== "ui") throw new Error("not a tree");
    const view = new ViewTree();
    expect(view.apply(pictureRecords(a.node))).toEqual([]);
    expect(view.rootChildren).toHaveLength(1);
  });
});

describe("a picture's `__proto__` key", () => {
  it("is a plain prop, never the props' prototype", () => {
    const answer = readFrameAnswer('{"papoteUi":1,"root":{"tag":"ui-text","props":{"__proto__":{"polluted":true},"tone":{"__proto__":{"deep":1}}}}}');
    if (answer.kind !== "ui" || answer.node.kind !== "element") throw new Error("expected a tree");
    const props = answer.node.props;
    expect("polluted" in props).toBe(false);
    expect(Object.hasOwn(props, "__proto__")).toBe(true);
    const tone = props.tone as Record<string, unknown>;
    expect("deep" in tone).toBe(false);
  });
});
