// A stand-in for the shell, to run a demo view in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers and `saveConfig`s
// with its host, with how the demo's views are `init`ed and what only they need: the commands they
// send their rich widgets and the routes they navigate to.

import { FakeShell as CommonFakeShell, type Message, type Node } from "@papote/plugin-common/testing";

export type { ConfigHost, Handler, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  /** The commands the view sent its rich widgets (`ui-log`'s `append`, `clear`…), in order. */
  readonly commands: { node: string; name: string; args: Record<string, unknown> }[] = [];
  /** The `route` of each `navigate` the view sent, in order. */
  readonly navigations: string[] = [];

  init(slot: string, context: Record<string, unknown>, size = "regular"): void {
    this.initView(slot, context, size);
  }

  context(context: Record<string, unknown>): void {
    this.sendContext(context);
  }

  /** The shell resends `init` with another size class (the panel was resized). */
  resize(slot: string, context: Record<string, unknown>, size: string): void {
    this.init(slot, context, size);
  }

  /** The shell resends `init` with another locale (the person switched language). */
  relocale(slot: string, context: Record<string, unknown>, locale: string): void {
    this.initView(slot, context, "regular", locale);
  }

  /** The texts of the toasts the view showed in `tone` (every toast when left out), in order. */
  told(tone?: string): string[] {
    return this.sent("toast").filter((t) => tone === undefined || t.tone === tone).map((t) => String(t.text));
  }

  /** A failure drawn in the layout, which the views never do: red text, an error state, a danger callout. */
  reds(): Node[] {
    return [...this.all("ui-text", { tone: "danger" }), ...this.all("ui-error-state"), ...this.all("ui-callout", { tone: "danger" })];
  }

  protected override onMessage(m: Message): boolean {
    if (m.t === "command") {
      this.commands.push({ node: String(m.node ?? ""), name: String(m.name ?? ""), args: m.args ?? {} });
      return true;
    }
    if (m.t === "navigate") {
      this.navigations.push(String(m.route ?? ""));
      return true;
    }
    return false;
  }
}
