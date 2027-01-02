// A stand-in for the shell, to run the Dashboard tab (views/dashboard.ts) in a test: the common
// FakeShell (@papote/plugin-common/testing) with how that view is `init`ed and given its context,
// and the shell's rule for an automation's acts (`approveAutomation`, `runAutomation`,
// `revokeAutomation`): one per press of the person's, answered by the test's stand-in core.

import { FakeShell as CommonFakeShell, type Message, type Node } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

/** How an act on an automation is answered: its value, or the error the view's promise rejects with. */
export type ActAnswer = { ok: true; value: unknown } | { ok: false; error: { code: string | number; message: string } };

/** A toast as the view sends it. */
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

  override install(): void {
    super.install();
    FakeShell.installed = this;
  }

  /** The stand-in core: answers an act the press allows. Without one, the common fake's answer. */
  acts: ((act: unknown, key: unknown, hash: unknown) => ActAnswer) | null = null;
  /** The press has passed (a save that took over a second): its act is refused `no-gesture`. */
  pressPassed = false;
  /** Whether the last press of the person's still has its one act. */
  private free = false;

  init(path: string[] = [], size = "wide"): void {
    this.initView("shell.tab", { tab: "dashboard", path, query: {} }, size);
  }

  context(path: string[]): void {
    this.sendContext({ tab: "dashboard", path, query: {} });
  }

  /**
   * While `on`, `settle` does not wait for a call's answer (a test holding one on purpose). Turned
   * off only once the held call was answered and settled, so the count of calls awaited holds.
   */
  holdCalls(on: boolean): void {
    this.settleWaitsForCalls = !on;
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

  /** The red text in the tree: a failure drawn in the layout, which the view never does. */
  reds(): Node[] {
    return [...this.all("ui-text", { tone: "danger" }), ...this.all("ui-callout", { tone: "danger" })];
  }

  /** The buttons reading `words`, and the icon buttons whose label starts with them (a panel's head holds icons only). */
  buttons(words: string): Node[] {
    return [...this.all("ui-button").filter((n) => this.textOf(n) === words), ...this.all("ui-icon-button").filter((n) => String(n.props.label).startsWith(words))];
  }

  /** The person opens the ⋯ menu of the panel `title` and selects `item` (one of a submenu's too). */
  async choose(title: string, item: string): Promise<void> {
    this.event(this.one("ui-icon-button", { label: `Actions for ${title}` }), "press");
    await this.settle();
    this.event(this.one("ui-menu-item", { label: item }), "select");
    await this.settle();
  }

  /** An event of the person's: a new press, with one act on an automation. */
  override event(node: Node, name: string, payload: unknown = null): void {
    this.free = true;
    super.event(node, name, payload);
  }

  protected override onMessage(message: Message): boolean {
    if (message.t !== "automation") return false;
    let answer: ActAnswer | null = null;
    if (!this.free || this.pressPassed) {
      answer = { ok: false, error: { code: "no-gesture", message: "Papote approves, runs or turns off an automation for a view only right after the person's own press in it, one per press." } };
    } else {
      this.free = false;
      answer = this.acts?.(message.act, message.key, message.hash) ?? null;
    }
    if (answer === null) return false;
    this.post({ t: "result", id: message.id, ...answer });
    return true;
  }
}
