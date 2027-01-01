// A stand-in for the shell, to run the Browser tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the tab is `init`ed, given its context and shown or hidden.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

/** Turns of the timer queue: `settle` would wait for a call that is held on purpose. */
export const turns = async (): Promise<void> => { for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0)); };

export class FakeShell extends CommonFakeShell {
  /** `extra`: more of the context beside the route, such as the shell's `clickedLink`. */
  init(query: Record<string, unknown> = {}, extra: Record<string, unknown> = {}): void {
    this.initView("shell.tab", { tab: "browser", path: [], query, ...extra }, "wide");
  }

  context(query: Record<string, unknown>, extra: Record<string, unknown> = {}): void {
    this.sendContext({ tab: "browser", path: [], query, ...extra });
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
