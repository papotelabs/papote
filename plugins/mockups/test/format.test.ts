import { readFileSync } from "node:fs";
import { COMPONENTS } from "@papote/plugin";
import { describe, expect, it } from "vitest";
import { FENCE_LANGS, KINDS, UI_PROPS, UI_TAGS, detectKind, fenceOf, htmlSize, kindOfLang, parseUi } from "../shared/format.ts";

describe("kinds and fences", () => {
  it("names each kind's fence language, and tells a kind from the text", () => {
    for (const kind of KINDS) expect(kindOfLang(FENCE_LANGS[kind])).toBe(kind);
    expect(kindOfLang("mockup")).toBeNull();
    expect(detectKind('  {"tag":"ui-stack"}')).toBe("ui");
    expect(detectKind("<div>x</div>")).toBe("html");
    expect(detectKind("{\n  [OK]\n}")).toBe("wireframe");
    expect(detectKind("@startsalt\n{ x }\n@endsalt")).toBe("wireframe");
  });

  it("fences a source with more backticks than it holds", () => {
    expect(fenceOf("html", "<p>x</p>")).toBe("```mockup-html\n<p>x</p>\n```");
    expect(fenceOf("ui", "a ```` b\n")).toBe("`````mockup-ui\na ```` b\n`````");
  });

  it("reads an HTML mockup's size", () => {
    expect(htmlSize("<p>")).toEqual({ width: 1024, minHeight: 0 });
    expect(htmlSize('<meta name="mockup-size" content="390x844">')).toEqual({ width: 390, minHeight: 844 });
    expect(htmlSize("<meta content='1280' name='mockup-size'>").width).toBe(1280);
    expect(htmlSize('<meta name="mockup-size" content="99999">').width).toBe(2400);
  });
});

describe("the ui kind", () => {
  it("keeps only components and props the shell takes", () => {
    for (const [tag, props] of Object.entries(UI_PROPS)) {
      const spec = COMPONENTS[tag as keyof typeof COMPONENTS];
      expect(spec, tag).toBeDefined();
      for (const prop of props) expect(spec.props as readonly string[], `${tag}.${prop}`).toContain(prop);
    }
  });

  it("lists the same components as the backend's check", () => {
    const rust = readFileSync(new URL("../backend/src/check.rs", import.meta.url), "utf8");
    const list = /UI_TAGS: \[&str; \d+\] = \[([^\]]+)\]/.exec(rust)?.[1] ?? "";
    const tags = [...list.matchAll(/"([a-z-]+)"/g)].map((m) => m[1] ?? "");
    const byCode = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
    expect(tags.sort(byCode)).toEqual([...UI_TAGS].sort(byCode));
  });

  it("reads a tree, short tags and a width; drops unknown props and fills required ones", () => {
    const read = parseUi(JSON.stringify({ width: 300, root: { tag: "stack", props: { gap: 2, onClick: "x", keys: ["F2"] }, children: ["Hi", { tag: "icon-button" }, 7] } }));
    expect(read.ok).toBe(true);
    if (!read.ok) return;
    expect(read.value.width).toBe(300);
    expect(read.value.root).toEqual({
      tag: "ui-stack",
      props: { gap: 2 },
      children: ["Hi", { tag: "ui-icon-button", props: { icon: "circle", label: "Button" }, children: [] }, "7"],
    });
  });

  it("reads a node alone, and clamps the width", () => {
    const read = parseUi('{ "tag": "ui-text", "children": "x" }');
    expect(read.ok && read.value.width).toBe(960);
    const wide = parseUi('{ "width": 99999, "root": { "tag": "ui-text" } }');
    expect(wide.ok && wide.value.width).toBe(2400);
  });

  it("cleans options and columns", () => {
    const read = parseUi(JSON.stringify({ tag: "ui-select", props: { options: ["a", { value: "b", label: "B", detail: "d" }, 3, { label: "c" }] } }));
    expect(read.ok && read.value.root.props.options).toEqual([{ value: "a", label: "a" }, { value: "b", label: "B", detail: "d" }, { value: "c", label: "c" }]);
    const table = parseUi(JSON.stringify({ tag: "ui-table", props: { columns: ["Name", { label: "Size", align: "end" }, { nope: 1 }] } }));
    expect(table.ok && table.value.root.props.columns).toEqual([{ label: "Name" }, { label: "Size", align: "end" }]);
  });

  it("refuses what the shell would", () => {
    const why = (source: unknown) => {
      const read = parseUi(typeof source === "string" ? source : JSON.stringify(source));
      return read.ok ? "" : read.message;
    };
    expect(why("{")).toMatch(/not JSON/);
    expect(why({ tag: "ui-dialog" })).toMatch(/is not a component/);
    expect(why({ tag: "ui-tab" })).toMatch(/stands only in ui-tabs/);
    expect(why({ tag: "ui-tabs", children: [{ tag: "ui-text" }] })).toMatch(/holds only ui-tab/);
    expect(why({ tag: "ui-switch", children: ["x"] })).toMatch(/holds no children/);
    expect(why("\"text\"")).toMatch(/is a component/);
    let deep: unknown = { tag: "ui-stack" };
    for (let i = 0; i < 50; i++) deep = { tag: "ui-stack", children: [deep] };
    expect(why(deep)).toMatch(/deeper/);
  });
});
