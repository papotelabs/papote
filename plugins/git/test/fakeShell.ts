// A stand-in for the shell, to run the Git tab (views/tab.ts) and the Changes pane (views/pane.ts)
// in a test: the common FakeShell (@papote/plugin-common/testing) with how those two views are
// `init`ed and given their context.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(path: string[] = [], size = "wide", query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "git", path, query }, size);
  }

  /** `init` of a pane of the Git tab, the work area at `path`. */
  initPane(path: string[] = [], size = "compact", query: Record<string, string> = {}): void {
    this.initView("shell.pane", { pane: "changes", tab: "git", route: { tab: "git", path, query } }, size);
  }

  /** `init` sent again with another locale, as the shell does when the person changes it. */
  relocale(locale: string, path: string[] = [], size = "wide", query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "git", path, query }, size, locale);
  }

  /** `settle` stops waiting for answers still out: a test holds one to answer it later. */
  holdCalls(): void {
    this.settleWaitsForCalls = false;
  }

  context(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ tab: "git", path, query });
  }

  paneContext(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ pane: "changes", tab: "git", route: { tab: "git", path, query } });
  }
}
