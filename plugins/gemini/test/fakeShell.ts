// A stand-in for the shell, to run a view of this plugin in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers, with how these
// views are `init`ed and given their context.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(slot: string, context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.initView(slot, context, size, locale);
  }

  context(context: Record<string, unknown>): void {
    this.sendContext(context);
  }

  /** `settle` stops waiting for the calls a test holds, so it can answer them in its own order. */
  holdCalls(): void {
    this.settleWaitsForCalls = false;
  }
}
