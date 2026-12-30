// The page header family of the contract (packages/plugin/src/pageHeader.ts): the entries in
// COMPONENTS, the types a view's nodes take, and a Git diff header built with `el`.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the page header components", () => {
  it("lists a header that holds one meta line, the meta line only in a header, and a toolbar with children", () => {
    expect(COMPONENTS["ui-page-header"]).toEqual({ props: ["title", "icon", "badge", "meta", "truncate", "lead", "menu", "menuContext", "wandSlot"], events: [], children: true, most: { "ui-page-meta": 1 } });
    expect(COMPONENTS["ui-page-meta"]).toEqual({ props: [], events: [], children: true, within: ["ui-page-header"] });
    expect(COMPONENTS["ui-page-toolbar"]).toEqual({ props: ["label", "items", "overflowLabel", "nowrap"], events: ["press"], children: true });
  });

  it("keeps ui-toolbar as it was", () => {
    expect(COMPONENTS["ui-toolbar"]).toEqual({ props: ["label", "items", "overflowLabel"], events: ["press"], children: false });
  });

  it("builds a Git diff header", () => {
    const v = createView(port);
    const header = v.el("ui-page-header", { title: ".papote/wiki/project/todo.md", truncate: "middle", badge: { label: "M", tone: "warning" }, meta: "Modified" }, [
      v.el("ui-page-meta", {}, [v.el("ui-text", { tone: "success" }, ["+28"]), v.el("ui-text", { tone: "danger" }, ["−29"])]),
      v.el("ui-page-toolbar", { label: "File actions", items: [{ key: "blame", label: "Blame", icon: "clock", show: "auto" }] }, [
        v.el("ui-segmented", { label: "Layout", value: "split", options: [{ value: "inline", label: "Unified" }, { value: "split", label: "Split" }] }),
        v.el("ui-select", { label: "Whitespace", value: "all", options: [{ value: "all", label: "Show all" }] }),
      ], { press: () => undefined }),
    ]);
    expect(header.tag).toBe("ui-page-header");
    expect(header.children.map((c) => (c.kind === "element" ? c.tag : c.data))).toEqual(["ui-page-meta", "ui-page-toolbar"]);
  });

  it("takes a menu place and its facts, as a ui-stack does", () => {
    const v = createView(port);
    const header = v.el("ui-page-header", { title: "src/main.rs", menu: "files.editor", menuContext: { path: "src/main.rs" } });
    expect(header.props).toMatchObject({ menu: "files.editor", menuContext: { path: "src/main.rs" } });
    expectTypeOf<ComponentProps["ui-page-header"]["menu"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<ComponentProps["ui-page-header"]["menuContext"]>().toEqualTypeOf<Record<string, unknown> | undefined>();
  });

  it("builds a header led by its tabs: the title kept for its name, the strip and a primary action in its toolbar", () => {
    const v = createView(port);
    const strip = v.el("ui-tabs", { label: "Dashboards", addLabel: "New dashboard" }, [v.el("ui-tab", { key: "a", label: "Home", icon: "layout-dashboard", current: true })], { add: () => undefined });
    const header = v.el("ui-page-header", { title: "Dashboard", lead: "tabs", meta: "10 panels" }, [
      v.el("ui-page-toolbar", { label: "Dashboard actions", items: [{ key: "add-panel", label: "Add panel", icon: "plus", tone: "primary" }, { key: "delete", label: "Delete", show: "menu" }] }, [strip], { press: () => undefined }),
    ]);
    expect(header.props).toMatchObject({ title: "Dashboard", lead: "tabs", meta: "10 panels" });
    expectTypeOf<ComponentProps["ui-page-header"]["lead"]>().toEqualTypeOf<"title" | "tabs" | undefined>();
  });

  it("types their props and events", () => {
    expectTypeOf<ComponentProps["ui-page-header"]["truncate"]>().toEqualTypeOf<"end" | "middle" | undefined>();
    expectTypeOf<ComponentProps["ui-page-header"]["title"]>().toEqualTypeOf<string>();
    expectTypeOf<NonNullable<ComponentProps["ui-page-header"]["badge"]>["label"]>().toEqualTypeOf<string>();
    expectTypeOf<ComponentEvents["ui-page-toolbar"]["press"]>().toEqualTypeOf<{ key: string }>();
    expectTypeOf<NonNullable<ComponentProps["ui-page-toolbar"]["items"]>[number]["show"]>().toEqualTypeOf<"always" | "auto" | "menu" | undefined>();
  });
});
