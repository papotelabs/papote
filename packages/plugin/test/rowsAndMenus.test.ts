// The contract's rows that move, row events, span rows, submenus and menu headings, the card's
// header and the badge's mark (packages/plugin/src/data.ts, list.ts, components.ts): their entries
// in COMPONENTS, their payload types, and nodes built through the view toolkit.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, MAX_MENU_DEPTH, type ComponentEvents, type ComponentProps } from "../src/components";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("rows that move", () => {
  it("are a flat list's and a table's, not a tree's", () => {
    expect(COMPONENTS["ui-list"].props).toContain("reorderable");
    expect(COMPONENTS["ui-list"].events).toContain("reorder");
    expect(COMPONENTS["ui-tree"].props).not.toContain("reorderable");
    expect(COMPONENTS["ui-tree"].events).not.toContain("reorder");
    expect(COMPONENTS["ui-table"].props).toEqual(expect.arrayContaining(["reorderable", "menu"]));
    expectTypeOf<ComponentEvents["ui-list"]["reorder"]>().toEqualTypeOf<{ key: string; from: number; to: number }>();
    expectTypeOf<ComponentEvents["ui-table"]["reorder"]>().toEqualTypeOf<{ key: string; from: number; to: number; before: string | null }>();
    expectTypeOf<ComponentProps["ui-list"]["reorderable"]>().toEqualTypeOf<boolean | undefined>();
  });

  it("are heard through the view toolkit", () => {
    const v = createView(port);
    const list = v.el("ui-list", { label: "Steps", count: 3, reorderable: true }, [], { reorder: (p) => { expectTypeOf(p.to).toEqualTypeOf<number>(); } });
    expect(list.events).toEqual(["reorder"]);
  });
});

describe("a table's row events and span rows", () => {
  it("sends rowclick and rowcontextmenu with a key, and takes a span row with any nodes", () => {
    expectTypeOf<ComponentEvents["ui-table"]["rowclick"]>().toEqualTypeOf<{ key: string; via: "mouse" | "key" }>();
    expectTypeOf<ComponentEvents["ui-table"]["rowcontextmenu"]>().toEqualTypeOf<{ key: string; x: number; y: number; via: "mouse" | "key" }>();
    const v = createView(port);
    const table = v.el("ui-table", { label: "Runs", columns: [{ label: "Run" }, { label: "State" }], reorderable: true }, [
      v.el("ui-table-row", { key: "r1", expandable: true, expanded: true, menuContext: { run: "r1" } }, ["Build", "done"]),
      v.el("ui-table-row", { key: "r1-log", span: true, detailOf: "r1" }, [v.el("ui-log", { log: "r1", label: "Output" })]),
    ], { rowclick: () => undefined, rowcontextmenu: () => undefined, reorder: () => undefined });
    expect(table.events).toEqual(["rowclick", "rowcontextmenu", "reorder"]);
  });
});

describe("menus", () => {
  it("hold headings, and items that hold items (a submenu), at most MAX_MENU_DEPTH levels", () => {
    expect(MAX_MENU_DEPTH).toBe(3);
    expect(COMPONENTS["ui-menu"].only).toEqual(["ui-menu-item", "ui-divider", "ui-menu-heading"]);
    expect(COMPONENTS["ui-menu-item"]).toMatchObject({ children: true, only: ["ui-menu-item", "ui-divider", "ui-menu-heading"], within: ["ui-menu", "ui-menu-item"], nest: 2 });
    expect(COMPONENTS["ui-menu-heading"]).toMatchObject({ props: ["label"], events: [], children: false, within: ["ui-menu", "ui-menu-item"] });
    const v = createView(port);
    const menu = v.el("ui-menu", { label: "Actions", open: true }, [
      v.el("ui-menu-heading", { label: "Run" }),
      v.el("ui-menu-item", { label: "Start" }, [], { select: () => undefined }),
      v.el("ui-menu-item", { label: "Move to" }, [v.el("ui-menu-item", { label: "Left" }), v.el("ui-divider", {})]),
    ]);
    expect(menu.children).toHaveLength(3);
  });
});

describe("the card and the badge", () => {
  it("has an optional title, a label, a header slot (one), and a badge mark", () => {
    expect(COMPONENTS["ui-card"].props).toEqual(["title", "subtitle", "icon", "level", "label"]);
    expect(COMPONENTS["ui-card"].most).toEqual({ "ui-card-header": 1 });
    expect(COMPONENTS["ui-card-header"]).toMatchObject({ within: ["ui-card"], children: true });
    expectTypeOf<ComponentProps["ui-card"]["title"]>().toEqualTypeOf<string | undefined>();
    expect(COMPONENTS["ui-badge"].props).toEqual(["icon", "tone", "mark"]);
    expectTypeOf<ComponentProps["ui-badge"]["mark"]>().toEqualTypeOf<boolean | undefined>();
    const v = createView(port);
    const card = v.el("ui-card", { label: "Disk" }, [v.el("ui-card-header", {}, [v.el("ui-badge", { tone: "success", mark: true }, ["Healthy"])]), "body"]);
    expect(card.tag).toBe("ui-card");
  });
});
