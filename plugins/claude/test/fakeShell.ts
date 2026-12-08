// A stand-in for the shell, to run a view of this plugin in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers and `saveConfig`s
// with its host, with how these views are `init`ed and given their context.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { ConfigHost, Handler, Node } from "@papote/plugin-common/testing";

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

  /** The shell resends `init` with another size class (the panel was resized). */
  resize(slot: string, context: Record<string, unknown>, size: string): void {
    this.init(slot, context, size);
  }
}
