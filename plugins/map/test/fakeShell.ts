// A stand-in for the shell, to run a Map view in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers, with how the
// Map's views are `init`ed, the routes they navigate to and the toasts they show.

import { FakeShell as CommonFakeShell, type Message, type Node } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

/** A toast as a view sends it. */
export interface Toast {
  t: "toast";
  id: string;
  text: string;
  tone?: string;
  action?: { label: string };
}

export class FakeShell extends CommonFakeShell {
  /** The shell installed last: the view of the test running talks to it. */
  static installed: FakeShell | null = null;
  /** The `route` of each `navigate` the view sent, in order. */
  readonly navigations: string[] = [];
  /** The `query` of each `navigate` that changes the view's own address (no route), in order. */
  readonly queries: Record<string, unknown>[] = [];

  override install(): void {
    super.install();
    FakeShell.installed = this;
  }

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

  /** The toasts the view sent, in order: a failure is in the danger tone, a start neutral; one with the `id` of an earlier one replaces it on screen. */
  toasts(): Toast[] {
    return this.sent("toast") as unknown as Toast[];
  }

  /** The texts of the toasts in `tone` (every toast when left out), in order. */
  told(tone?: string): string[] {
    return this.toasts().filter((t) => tone === undefined || t.tone === tone).map((t) => t.text);
  }

  /** The person presses the button of the toast `id` (its Retry), as the shell's `toast-action`. */
  pressToast(id: string): void {
    this.post({ t: "toast-action", id });
  }

  /** A failure drawn in the layout, which the views never do: red text, an error state, a danger banner. A form's `error` is not one. */
  reds(): Node[] {
    return [...this.all("ui-text", { tone: "danger" }), ...this.all("ui-callout", { tone: "danger" })];
  }

  protected override onMessage(m: Message): boolean {
    if (m.t === "navigate") {
      if (m.route === undefined) this.queries.push((m.query ?? {}) as Record<string, unknown>);
      else this.navigations.push(String(m.route));
      return true;
    }
    return false;
  }
}
