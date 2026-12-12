// A stand-in for the shell, to run the Wiki tab (views/tab.ts) and the Pages pane (views/pages.ts)
// in a test: the common FakeShell (@papote/plugin-common/testing) with how those two views are
// `init`ed and given their context.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(path: string[] = [], size = "wide", query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "wiki", path, query }, size);
  }

  /** `init` of a pane of the Wiki tab, the work area at `path`. */
  initPane(path: string[] = [], size = "compact"): void {
    this.initView("shell.pane", { pane: "pages", tab: "wiki", route: { tab: "wiki", path, query: {} } }, size);
  }

  context(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ tab: "wiki", path, query });
  }

  paneContext(path: string[]): void {
    this.sendContext({ pane: "pages", tab: "wiki", route: { tab: "wiki", path, query: {} } });
  }
}
