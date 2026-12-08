// `ui-frame` and the page view's types in the contract (packages/plugin/src/frame.ts, page.ts): the
// entry in COMPONENTS, its props, and a page module typed as an author writes one.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { FRAME_HEIGHT, type FrameProps } from "../src/frame";
import type { PageContext, PageEvent, PageModule } from "../src/page";
import type { RefusalCode } from "../src/protocol";

describe("ui-frame", () => {
  it("has src, title, height, allow and sandbox in; nothing out, no children", () => {
    expect(COMPONENTS["ui-frame"]).toEqual({ props: ["src", "title", "height", "allow", "sandbox"], events: [], children: false });
    expectTypeOf<ComponentProps["ui-frame"]>().toEqualTypeOf<FrameProps>();
    expectTypeOf<keyof ComponentEvents["ui-frame"]>().toEqualTypeOf<never>();
    expectTypeOf<"bad-frame">().toExtend<RefusalCode>();
    expect(FRAME_HEIGHT).toEqual({ min: 4, max: 80 });
  });
});

describe("a page module", () => {
  it("types mount with or without a cleanup, and the events ctx.on takes", () => {
    const plain = { mount: (root: ShadowRoot | HTMLElement) => { root.textContent = "x"; } } satisfies PageModule;
    const cleaned = { mount: (_root: ShadowRoot | HTMLElement, ctx: PageContext) => ctx.on("context", () => undefined) } satisfies PageModule;
    const later = { mount: () => Promise.resolve(() => undefined) } satisfies PageModule;
    expect([plain, cleaned, later]).toHaveLength(3);
    expectTypeOf<PageEvent>().toEqualTypeOf<"context" | "environment" | "visible" | "hidden" | "event">();
  });
});
