// The copy family of the contract (packages/plugin/src/copy.ts): the entries in COMPONENTS, the
// nodes a view makes and the events's payloads.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { COPY_TEXT_MAX, type CopyErrorCode } from "../src/copy";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the copy components", () => {
  it("lists both, drawn from props alone, with the text and two events", () => {
    for (const tag of ["ui-copy-button", "ui-code-block"] as const) {
      expect(COMPONENTS[tag].children).toBe(false);
      expect(COMPONENTS[tag].props).toContain("text");
      expect(COMPONENTS[tag].events).toEqual(["copied", "error"]);
    }
  });

  it("takes them as nodes with their props", () => {
    const v = createView(port);
    const nodes = [
      v.el("ui-copy-button", { text: "1234", label: "Copy PID", copiedLabel: "Copied" }),
      v.el("ui-code-block", { text: "docker ps", language: "bash", wrap: true }),
    ];
    expect(nodes.map((n) => n.tag)).toEqual(["ui-copy-button", "ui-code-block"]);
  });

  it("types the props and the events", () => {
    expectTypeOf<ComponentProps["ui-copy-button"]["text"]>().toEqualTypeOf<string>();
    expectTypeOf<ComponentProps["ui-code-block"]["wrap"]>().toEqualTypeOf<boolean | undefined>();
    expectTypeOf<ComponentEvents["ui-copy-button"]["copied"]>().toEqualTypeOf<null>();
    expectTypeOf<ComponentEvents["ui-code-block"]["error"]["code"]>().toEqualTypeOf<CopyErrorCode>();
    expect(COPY_TEXT_MAX).toBeGreaterThan(0);
  });
});
