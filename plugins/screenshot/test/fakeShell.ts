// A stand-in for the shell, to run the camera view (views/camera.ts) in a test: the common
// FakeShell (@papote/plugin-common/testing), which applies the view's records to a tree as the
// shell's `plugins/tree.ts` does and keeps every message the view sent (toasts among them), with
// how the camera is `init`ed and what only it needs: its toasts and the `open` values it set.

import { FakeShell as CommonFakeShell, type Node, type ShellRecord } from "@papote/plugin-common/testing";

export type { Node } from "@papote/plugin-common/testing";

/** What the camera view sends the shell. */
interface Message {
  t: string;
  records?: ShellRecord[];
  text?: string;
  tone?: string;
}

export class FakeShell extends CommonFakeShell<Message> {
  init(locale = "en"): void {
    this.initView("shell.status", { id: "camera" }, "regular", locale);
  }

  /** The `open` values the view set on `node`, in order. */
  opens(node: Node): unknown[] {
    return this.records.flatMap((r) => (r.op === "prop" && r.id === node.id && r.name === "open" ? [r.value] : []));
  }

  toasts(): Message[] {
    return this.messages.filter((m) => m.t === "toast");
  }
}
