// A stand-in for the shell, to run a view of this plugin in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers, with how these
// views are `init`ed and given their context.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

/**
 * Hides the view a previous test left running: its pollers stop, so none of its reads reaches the
 * next test's shell (every shell installs itself as the same global scope, and a read's id could
 * answer the next view's call of the same id).
 */
export async function retire(shell: FakeShell | undefined): Promise<void> {
  if (!shell) return;
  shell.post({ t: "hidden" });
  await shell.settle();
}

export class FakeShell extends CommonFakeShell {
  init(slot: string, context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.initView(slot, context, size, locale);
  }

  context(context: Record<string, unknown>): void {
    this.sendContext(context);
  }

  /** From now on `settle` does not wait for a handler's answer: a test may hold one back. */
  holdable(): void {
    this.settleWaitsForCalls = false;
  }
}
