// A stand-in for the shell, to run the Runner tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the tab is `init`ed and given a new address.

import { Refusal } from "./backend.ts";
import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(query: Record<string, string> = {}, size = "wide"): void {
    this.initView("shell.tab", { tab: "runner", path: [], query }, size);
  }

  protected override failure(e: unknown): { code: string | number; message: string; data?: { reason: string } } {
    const base = super.failure(e);
    return e instanceof Refusal ? { ...base, data: { reason: e.reason } } : base;
  }

  /** The address moved to `query`. */
  address(query: Record<string, string>): void {
    this.sendContext({ tab: "runner", path: [], query });
  }
}
