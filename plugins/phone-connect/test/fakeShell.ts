// A stand-in for the shell, to run a Phone connect view in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the views are `init`ed, the routes they navigate to and
// the toasts they show.

import { FakeShell as CommonFakeShell, type Message } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

/** A toast as a view sends it. */
export interface Toast {
  t: "toast";
  id: string;
  text: string;
  tone?: string;
}

export class FakeShell extends CommonFakeShell {
  /** The `route` of each `navigate` the view sent, in order. */
  readonly navigations: string[] = [];

  init(slot: string, size = "regular", locale = "en"): void {
    this.initView(slot, {}, size, locale);
  }

  /** The toasts the view sent, in order. */
  toasts(): Toast[] {
    return this.sent("toast") as unknown as Toast[];
  }

  protected override onMessage(m: Message): boolean {
    if (m.t === "navigate") {
      this.navigations.push(String(m.route ?? ""));
      return true;
    }
    return false;
  }
}
