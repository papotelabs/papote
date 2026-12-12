// The feedback family of the contract (packages/plugin/src/feedback.ts): its entries in COMPONENTS,
// its events and the nodes the view toolkit builds from them.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the feedback components", () => {
  it("lists their props and events", () => {
    expect(COMPONENTS["ui-callout"].props).toEqual(["tone", "title", "icon", "dismissible", "details", "detailsOpen", "dismissLabel", "detailsLabel", "hideDetailsLabel"]);
    expect(COMPONENTS["ui-callout"].events).toEqual(["dismiss", "toggle"]);
    expect(COMPONENTS["ui-error-state"]).toMatchObject({ events: ["retry"], children: true });
    expect(COMPONENTS["ui-confirm"].events).toEqual(["confirm", "close"]);
    expect(COMPONENTS["ui-form-dialog"].props).toEqual(expect.arrayContaining(["error", "submitLabel", "busy", "submitDisabled"]));
    expect(COMPONENTS["ui-disclosure"].events).toEqual(["toggle"]);
    expectTypeOf<ComponentEvents["ui-callout"]["toggle"]>().toEqualTypeOf<{ open: boolean }>();
    expectTypeOf<ComponentEvents["ui-disclosure"]["toggle"]>().toEqualTypeOf<{ open: boolean }>();
    expectTypeOf<ComponentProps["ui-form-dialog"]["error"]>().toEqualTypeOf<string | undefined>();
  });

  it("builds nodes through the view toolkit and records the events listened to", () => {
    const v = createView(port);
    const callout = v.el("ui-callout", { tone: "danger", dismissible: true, details: "stack" }, ["Failed"], { dismiss: () => undefined, toggle: () => undefined });
    const error = v.el("ui-error-state", { title: "Could not read", text: "disk" }, [], { retry: () => undefined });
    const confirm = v.el("ui-confirm", { open: true, title: "Delete?", tone: "danger", confirmLabel: "Delete" }, [], { confirm: () => undefined, close: () => undefined });
    const form = v.el("ui-form-dialog", { open: true, title: "New", error: "Name taken" }, [v.el("ui-text-field", { label: "Name" })], { submit: () => undefined, close: () => undefined });
    const fold = v.el("ui-disclosure", { label: "More", open: false }, ["body"], { toggle: () => undefined });
    expect(callout.events).toEqual(["dismiss", "toggle"]);
    expect(error.events).toEqual(["retry"]);
    expect(confirm.events).toEqual(["confirm", "close"]);
    expect(form.events).toEqual(["submit", "close"]);
    expect(fold.events).toEqual(["toggle"]);
  });
});
