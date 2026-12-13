// A page view's `ctx.proposeConversation` contract (src/page.ts): the worker view's options,
// limits and refusal class, from one copy. The shell's side is tested in
// shell/test/pageViewPropose.test.ts.

import { describe, expect, expectTypeOf, it } from "vitest";
import * as page from "../src/page";
import type { PageContext, ProposeOptions, ProposeResult, ViewAskErrorCode } from "../src/page";
import { CallError as RootCallError } from "../src/index";
import { CallError as ViewCallError } from "../src/view/index";
import { PROPOSE_TASK_MAX, type ViewAskErrorCode as WorkerAskErrorCode } from "../src/viewAsks";

describe("@papote/plugin/page", () => {
  it("rejects with the worker view's own CallError, so e.code reads alike", () => {
    expect(page.CallError).toBe(ViewCallError);
    expect(page.CallError).toBe(RootCallError);
    const e = new page.CallError("no-gesture", "not within a press");
    expect(e).toMatchObject({ name: "CallError", code: "no-gesture", message: "not within a press" });
  });

  it("shares the worker view's limits and types", () => {
    expect(page.PROPOSE_TASK_MAX).toBe(PROPOSE_TASK_MAX);
    expect(page.ASK_TITLE_MAX).toBe(120);
    expect(page.ACT_GESTURE_MS).toBe(1000);
    expectTypeOf<ViewAskErrorCode>().toEqualTypeOf<WorkerAskErrorCode>();
    expectTypeOf<PageContext["proposeConversation"]>().toEqualTypeOf<(options: ProposeOptions) => Promise<ProposeResult>>();
  });
});
