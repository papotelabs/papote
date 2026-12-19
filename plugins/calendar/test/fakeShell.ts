// A stand-in for the shell, to run a Calendar view in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers, with how the
// views are `init`ed and the addresses they navigate to.

import { FakeShell as CommonFakeShell, type Message } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  /** Each `navigate` the view sent: its `route`, or its `query` as JSON, in order. */
  readonly navigations: string[] = [];

  init(slot: string, context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.initView(slot, context, size, locale);
  }

  context(context: Record<string, unknown>): void {
    this.sendContext(context);
  }

  /** The shell resends `init` with another size class or locale: the view hears what changed. */
  environment(slot: string, context: Record<string, unknown>, size: string, locale: string): void {
    this.initView(slot, context, size, locale);
  }

  /** The view is shown again, or hidden. */
  visibility(visible: boolean): void {
    this.post({ t: visible ? "visible" : "hidden" });
  }

  protected override onMessage(m: Message): boolean {
    if (m.t === "navigate") {
      this.navigations.push(typeof m.route === "string" ? m.route : JSON.stringify(m.query ?? {}));
      return true;
    }
    return false;
  }
}
