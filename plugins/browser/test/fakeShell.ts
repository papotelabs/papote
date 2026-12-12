// A stand-in for the shell, to run the Browser tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the tab is `init`ed, given its context and shown or hidden.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(query: Record<string, unknown> = {}): void {
    this.initView("shell.tab", { tab: "browser", path: [], query }, "wide");
  }

  context(query: Record<string, unknown>): void {
    this.sendContext({ tab: "browser", path: [], query });
  }

  /** The shell shows or hides the tab. */
  shown(visible: boolean): void {
    this.post({ t: visible ? "visible" : "hidden" });
  }

  dispose(): void {
    this.post({ t: "dispose" });
  }

  /** The `navigate` messages the tab sent. */
  navigations(): unknown[] {
    return this.sent("navigate");
  }
}
