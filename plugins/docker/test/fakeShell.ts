// A stand-in for the shell, to run the Docker tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the tab is `init`ed.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(size = "wide"): void {
    this.initView("shell.tab", { tab: "docker", path: [], query: {} }, size);
  }
}
