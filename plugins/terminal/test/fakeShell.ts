// A stand-in for the shell, to run the Terminal tab (views/tab.ts) in a test: the common
// FakeShell (@papote/plugin-common/testing) with how the tab is `init`ed with an address, shown or
// hidden, and how its address moves (a `navigate` is kept and answered with the new context, as
// the shell does).

import { FakeShell as CommonFakeShell, type Message } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

export interface Navigation {
  query: Record<string, string>;
  replace: boolean;
}

export class FakeShell extends CommonFakeShell {
  /** Every `navigate` the view sent, in order. */
  readonly navigations: Navigation[] = [];
  /** The address's query as it stands. */
  query: Record<string, string> = {};

  init(query: Record<string, string> = {}, locale = "en"): void {
    this.query = query;
    this.initView("shell.tab", { tab: "terminal", path: [], query }, "wide", locale);
  }

  /** The shell shows or hides the tab. */
  shown(visible: boolean): void {
    this.post({ t: visible ? "visible" : "hidden" });
  }

  /** The person (or a command) moves the address. */
  go(query: Record<string, string>): void {
    this.query = query;
    this.sendContext({ tab: "terminal", path: [], query });
  }

  protected override onMessage(message: Message): boolean {
    if (message.t !== "navigate") return false;
    const m = message as unknown as { query?: Record<string, string>; replace?: boolean };
    this.navigations.push({ query: m.query ?? {}, replace: m.replace === true });
    this.go(m.query ?? {});
    return true;
  }
}
