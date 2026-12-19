// A stand-in for the shell, to run a Map view in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers, with how the
// Map's views are `init`ed and the routes they navigate to.

import { FakeShell as CommonFakeShell, type Message } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  /** The `route` of each `navigate` the view sent, in order. */
  readonly navigations: string[] = [];
  /** The toasts the view showed, in order. */
  readonly toasts: string[] = [];

  /** The `args` the shell would fetch each `ui-image` with: recorded after every batch of mutations, when they changed. */
  readonly imageFetches: Record<string, unknown>[] = [];
  private lastFetch = new Map<string, string>();

  protected override afterRecords(): void {
    for (const image of this.all("ui-image")) {
      const key = JSON.stringify([image.props.args, image.props.rev]);
      if (this.lastFetch.get(image.id) === key) continue;
      this.lastFetch.set(image.id, key);
      this.imageFetches.push(image.props.args as Record<string, unknown>);
    }
  }

  init(slot: string, context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.initView(slot, context, size, locale);
  }

  context(context: Record<string, unknown>): void {
    this.sendContext(context);
  }

  protected override onMessage(m: Message): boolean {
    if (m.t === "navigate") {
      this.navigations.push(String(m.route ?? ""));
      return true;
    }
    if (m.t === "toast") {
      this.toasts.push(String((m as { text?: unknown }).text ?? ""));
      return true;
    }
    return false;
  }
}
