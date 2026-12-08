// A stand-in for the shell, to run the Mockups tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing), with how the tab is `init`ed and given its address. `settle`
// does not wait for a call a test holds, so overlapping loads can be ordered by hand.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  protected override settleWaitsForCalls = false;

  init(path: string[] = []): void {
    this.initView("shell.tab", { tab: "mockups", path, query: {} }, "wide");
  }

  /** The tab's address changed. */
  go(path: string[]): void {
    this.sendContext({ tab: "mockups", path, query: {} });
  }
}
