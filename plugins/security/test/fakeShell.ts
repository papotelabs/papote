// A stand-in for the shell, to run the Security tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the tab is `init`ed.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(size = "wide", locale = "en"): void {
    this.initView("shell.tab", { tab: "security", path: [], query: {} }, size, locale);
  }

  /** The shell tells the view it was hidden or shown again. */
  visibility(visible: boolean): void {
    this.post({ t: visible ? "visible" : "hidden" });
  }
}
