// The navigation family of the contract (packages/plugin/src/navigation.ts): the entries in
// COMPONENTS, the types a view's nodes take, and the `collapse` prop of tabs and segmented.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the navigation components", () => {
  it("lists a breadcrumb, a toolbar, a split button and a picker, drawn from props alone", () => {
    expect(COMPONENTS["ui-breadcrumb"]).toEqual({ props: ["label", "items", "current", "moreLabel"], events: ["select"], children: false });
    expect(COMPONENTS["ui-toolbar"]).toEqual({ props: ["label", "items", "overflowLabel"], events: ["press"], children: false });
    expect(COMPONENTS["ui-split-button"].events).toEqual(["press", "select"]);
    expect(COMPONENTS["ui-picker"].events).toEqual(["change"]);
    expect(COMPONENTS["ui-picker"].props).toContain("filter");
  });

  it("takes them as nodes with their props", () => {
    const v = createView(port);
    const nodes = [
      v.el("ui-breadcrumb", { label: "Path", items: [{ key: "", label: "Wiki" }, { key: "a", label: "A" }] }),
      v.el("ui-toolbar", { label: "Actions", items: [{ key: "pull", label: "Pull", icon: "download", show: "auto" }] }),
      v.el("ui-split-button", { text: "Start", options: [{ key: "stop", label: "Stop", danger: true }] }),
      v.el("ui-picker", { label: "Branch", value: "main", options: [{ value: "main", label: "main" }], filter: false }),
    ];
    expect(nodes.map((n) => n.tag)).toEqual(["ui-breadcrumb", "ui-toolbar", "ui-split-button", "ui-picker"]);
  });

  it("types their events", () => {
    expectTypeOf<ComponentEvents["ui-breadcrumb"]["select"]>().toEqualTypeOf<{ key: string }>();
    expectTypeOf<ComponentEvents["ui-toolbar"]["press"]>().toEqualTypeOf<{ key: string }>();
    expectTypeOf<ComponentEvents["ui-split-button"]["press"]>().toEqualTypeOf<null>();
    expectTypeOf<ComponentEvents["ui-picker"]["change"]>().toEqualTypeOf<{ value: string }>();
    expectTypeOf<ComponentProps["ui-toolbar"]["items"][number]["show"]>().toEqualTypeOf<"always" | "auto" | "menu" | undefined>();
  });

  it("lets tabs and a segmented control collapse", () => {
    expect(COMPONENTS["ui-tabs"].props).toContain("collapse");
    expect(COMPONENTS["ui-segmented"].props).toContain("collapse");
    expectTypeOf<ComponentProps["ui-tabs"]["collapse"]>().toEqualTypeOf<boolean | undefined>();
    expectTypeOf<ComponentProps["ui-segmented"]["collapse"]>().toEqualTypeOf<boolean | undefined>();
  });
});
