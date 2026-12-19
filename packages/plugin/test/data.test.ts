// The data-display family of the contract (packages/plugin/src/data.ts, fileIcon.ts): its entries in
// COMPONENTS, the parent rules, the events, and the one file-icon table.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { fileIconOf } from "../src/fileIcon";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the table's extras", () => {
  it("sorts, selects, folds and has total rows, with its events", () => {
    expect(COMPONENTS["ui-table"].props).toEqual(["label", "columns", "sort", "selectable", "selected", "virtual", "reorderable", "menu"]);
    expect(COMPONENTS["ui-table"].events).toEqual(["sort", "select", "activate", "toggle", "rowclick", "rowcontextmenu", "reorder"]);
    expect(COMPONENTS["ui-table-row"].props).toEqual(["key", "depth", "expandable", "expanded", "kind", "span", "detailOf", "menuContext"]);
    expectTypeOf<ComponentEvents["ui-table"]["sort"]>().toEqualTypeOf<{ column: number; dir: "asc" | "desc" }>();
    expectTypeOf<ComponentProps["ui-table-row"]["kind"]>().toEqualTypeOf<"total" | "group" | undefined>();
    const heard: unknown[] = [];
    const v = createView(port);
    const table = v.el(
      "ui-table",
      { label: "Processes", columns: [{ label: "Name", sortable: true }, { label: "Memory", align: "end", sortable: true, hideBelow: "regular" }], sort: { column: 1, dir: "desc" }, selectable: true },
      [v.el("ui-table-row", { key: "1", depth: 1, expandable: true, expanded: false }, ["init", "4 MB"]), v.el("ui-table-row", { kind: "total" }, ["Total", "4 MB"])],
      { sort: (p) => { heard.push(p); }, select: (p) => { heard.push(p); } },
    );
    expect(table.events).toEqual(["sort", "select"]);
  });
});

describe("the new data components", () => {
  it("has a key-value list, a stat, a card, a findings list, a file icon and an item list, with their parent rules", () => {
    expect(COMPONENTS["ui-kv"]).toMatchObject({ only: ["ui-kv-item"] });
    expect(COMPONENTS["ui-kv-item"]).toMatchObject({ within: ["ui-kv"], children: true });
    expect(COMPONENTS["ui-card-actions"]).toMatchObject({ within: ["ui-card"] });
    expect(COMPONENTS["ui-stat"].children).toBe(false);
    expect(COMPONENTS["ui-findings"].events).toEqual(["open"]);
    expect(COMPONENTS["ui-item-list"]).toMatchObject({ only: ["ui-list-item"], events: ["select", "activate", "sort", "page", "reorder"] });
    expect(COMPONENTS["ui-list-item"].within).toContain("ui-item-list");
    expect(COMPONENTS["ui-list-item"].only).toContain("ui-link");
    // A quiet link (`emphasis: "low"`), cut on one line (`truncate`), as `ui-text` takes them.
    expect(COMPONENTS["ui-link"].props).toEqual(["href", "tone", "emphasis", "truncate"]);
    expectTypeOf<ComponentProps["ui-link"]["emphasis"]>().toEqualTypeOf<"low" | undefined>();
    expectTypeOf<ComponentProps["ui-link"]["truncate"]>().toEqualTypeOf<boolean | undefined>();
    expect(COMPONENTS["ui-list-item"].props).toEqual(expect.arrayContaining(["detail", "sortKeys"]));
    expectTypeOf<ComponentEvents["ui-findings"]["open"]>().toEqualTypeOf<{ key: string; group: string }>();
    expectTypeOf<ComponentProps["ui-stat"]["trend"]>().toEqualTypeOf<"up" | "down" | "flat" | undefined>();
  });

  it("builds nodes through the view toolkit", () => {
    const v = createView(port);
    const kv = v.el("ui-kv", { label: "Facts" }, [v.el("ui-kv-item", { label: "Path", mono: true }, ["/tmp"])]);
    const stat = v.el("ui-stat", { label: "Memory", value: "4 GB", delta: "+4%", trend: "up", deltaTone: "danger" });
    const card = v.el("ui-card", { title: "Runs", subtitle: "today" }, [v.el("ui-card-actions", {}, [v.el("ui-button", {}, ["Refresh"])]), "body"]);
    const findings = v.el("ui-findings", { label: "Problems", groups: [{ key: "a.ts", label: "a.ts", items: [{ key: "1", severity: "error", message: "No" }] }] }, [], { open: () => undefined });
    const list = v.el("ui-item-list", { label: "Runs", sortOptions: [{ id: "name", label: "Name" }], pageSize: 20, reorderable: true }, [
      v.el("ui-list-item", { key: "a", label: "A", detail: "first", sortKeys: { name: "a" } }, [v.el("ui-link", { href: "/x" }, ["open"])]),
    ]);
    expect([kv, stat, card, findings, list].map((n) => n.tag)).toEqual(["ui-kv", "ui-stat", "ui-card", "ui-findings", "ui-item-list"]);
    expect(findings.events).toEqual(["open"]);
  });
});

describe("fileIconOf", () => {
  it("names an icon from the extension, a folder, or the plain file", () => {
    expect(fileIconOf("src/main.rs")).toBe("file-code");
    expect(fileIconOf("a/b/data.JSON")).toBe("file-json");
    expect(fileIconOf("pic.png")).toBe("image");
    expect(fileIconOf("notes.md")).toBe("file-text");
    expect(fileIconOf("src", true)).toBe("folder");
    expect(fileIconOf("Makefile")).toBe("file");
    expect(fileIconOf("dir.d/file")).toBe("file");
    expect(fileIconOf("C:\\x\\a.ts")).toBe("file-code");
  });

  it("takes an extension that is a property of Object as an unknown one", () => {
    expect(fileIconOf("a.constructor")).toBe("file");
    expect(fileIconOf("a.__proto__")).toBe("file");
  });
});
