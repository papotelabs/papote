// A stand-in for the shell, to run the Dashboard tab (views/dashboard.ts) in a test: the common
// FakeShell (@papote/plugin-common/testing) with how that view is `init`ed and given its context.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(path: string[] = [], size = "wide"): void {
    this.initView("shell.tab", { tab: "dashboard", path, query: {} }, size);
  }

  context(path: string[]): void {
    this.sendContext({ tab: "dashboard", path, query: {} });
  }
}
