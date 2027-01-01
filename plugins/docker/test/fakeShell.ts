// A stand-in for the shell, to run the Docker tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the tab is `init`ed.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  /** Starts the tab at the address `path` and `query`. */
  init(size = "wide", path: string[] = [], query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "docker", path, query }, size);
  }

  /** The address moved (Back, a link). */
  address(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ tab: "docker", path, query });
  }
}
