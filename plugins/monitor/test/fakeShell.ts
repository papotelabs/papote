// A stand-in for the shell, to run the Monitor tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the tab is `init`ed, its context and its visibility.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(path: string[] = [], query: Record<string, string> = {}, size = "wide"): void {
    this.initView("shell.tab", { tab: "monitor", path, query }, size);
  }

  address(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ tab: "monitor", path, query });
  }

  hide(): void {
    this.post({ t: "hidden" });
  }

  show(): void {
    this.post({ t: "visible" });
  }
}
