// The components whose pixels never cross the worker: `ui-browser` and `ui-capture` (moved out of
// view.test.ts, for its length).

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

describe("the component list", () => {
  it("has ui-browser: page, label and quality in; live and error out; no pixels either way", () => {
    expect(COMPONENTS["ui-browser"]).toEqual({ props: ["page", "label", "quality", "takeOver"], events: ["live", "held", "error"], children: false });
    expectTypeOf<ComponentProps["ui-browser"]["page"]>().toEqualTypeOf<"person" | { conversation: string } | undefined>();
    expectTypeOf<ComponentEvents["ui-browser"]["live"]>().toEqualTypeOf<{ live: boolean }>();
  });

  it("has ui-capture: open, source and handle in; done, cancel and error out; no pixels either way", () => {
    expect(COMPONENTS["ui-capture"]).toEqual({ props: ["open", "source", "handle"], events: ["done", "cancel", "error"], children: false });
    expectTypeOf<ComponentProps["ui-capture"]["source"]>().toEqualTypeOf<"auto" | "window" | undefined>();
    expectTypeOf<ComponentEvents["ui-capture"]["error"]["code"]>().toEqualTypeOf<"no-permission" | "no-gesture" | "capture-failed" | "clipboard-failed">();
    const v = createView(fakePort().port);
    const capture = v.el("ui-capture", { open: true, source: "window" }, [], {
      done: (p) => { expectTypeOf(p).toEqualTypeOf<{ copied: true }>(); },
      cancel: (p) => { expectTypeOf(p).toEqualTypeOf<{ reason: "escape" | "button" }>(); },
    });
    expect(capture.props).toEqual({ open: true, source: "window" });
  });
});
