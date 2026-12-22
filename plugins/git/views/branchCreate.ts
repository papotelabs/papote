// "Create branch from here…" in the branch selector's dropdown (branchView.ts): a row with the
// button and where the branch would start, then, once pressed, a panel with the name's field. The
// field is the shell's (it owns its value), so it is made once per opening of the panel and kept
// while the person types; only what it says around it changes. The row's button is kept too, from
// one read of the branches to the next: drawn again, it would lose the focus.

import { el, refill, send, setProp, setText, text, type ElementNode, type WireText } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import { small } from "./branchPanels.ts";
import type { Words } from "./strings.ts";

/** What the box is drawn for: the branch list (null: none read, or the dropdown closed) and whether creating is off. */
export interface CreateState {
  w: Words;
  b: BranchesOk | null;
  /** An operation, a write under way, or a conversation's worktree looked at. */
  off: boolean;
}

export class CreateBox {
  readonly box: ElementNode<"ui-stack"> = el("ui-stack", { gap: 2 });
  private drawn = 0;
  private creating = false;
  private newName = "";
  private nameField: ElementNode<"ui-text-field"> | null = null;
  private createFrom: WireText | null = null;
  /** The row with the button and where the branch would start, while it shows. */
  private idle: { button: ElementNode<"ui-button">; from: WireText } | null = null;
  private state: CreateState | null = null;

  /** Creates the branch `name` (trimmed, never empty) and switches to it. */
  private readonly create: (name: string) => void;

  constructor(create: (name: string) => void) {
    this.create = create;
  }

  /** The name's panel, open on an empty field. */
  start(): void {
    this.creating = true;
    this.newName = "";
    this.nameField = null;
    if (this.state) this.draw(this.state);
  }

  /** Back to the row with the button (the dropdown closed, a branch created, Cancel). */
  reset(): void {
    this.creating = false;
  }

  /** The parts are made again at the next draw: their words changed with the locale. */
  forget(): void {
    this.nameField = null;
    this.idle = null;
  }

  private fill(nodes: ElementNode[]): void {
    send(...refill(this.box, this.drawn, nodes));
    this.drawn = nodes.length;
  }

  private submit(): void {
    const name = this.newName.trim();
    if (name !== "") this.create(name);
  }

  draw(state: CreateState): void {
    this.state = state;
    const { w, b, off } = state;
    if (!b) {
      this.nameField = null;
      this.idle = null;
      return this.fill([]);
    }
    const from = w.t("br.createFrom", { branch: b.detached ? "HEAD" : (b.branch ?? "HEAD"), head: b.head ?? "—" });
    if (!this.creating) {
      this.nameField = null;
      if (this.idle) {
        // Kept from one read to the next, so the button keeps the focus: only what it says changes.
        send(setText(this.idle.from, from), setProp(this.idle.button, "disabled", off));
        return;
      }
      const button = el("ui-button", { emphasis: "low", icon: "plus", disabled: off }, [w.t("br.create")], { press: () => this.start() });
      this.idle = { button, from: text(from) };
      return this.fill([el("ui-row", { gap: 2, align: "center", justify: "between" }, [button, el("ui-text", { size: "small", emphasis: "low" }, [this.idle.from])])]);
    }
    this.idle = null;
    if (this.nameField && this.createFrom) {
      // Kept while the person types: only what it says around it changes.
      send(setText(this.createFrom, w.t("br.createTitle", { from })), setProp(this.nameField, "disabled", off));
      return;
    }
    this.createFrom = text(w.t("br.createTitle", { from }));
    // The title above names it on screen, as the mockup's label does; this is its accessible name.
    this.nameField = el("ui-text-field", { label: w.t("br.createName"), labelHidden: true, value: this.newName, disabled: off }, [], {
      input: ({ value }) => { this.newName = value; },
      submit: ({ value }) => { this.newName = value; this.submit(); },
    });
    // The mockup's `.br-create`: the accent's soft box, its own padding.
    this.fill([
      el("ui-panel", { label: w.t("br.createName"), tone: "primary" }, [
        el("ui-text", { size: "small", emphasis: "high" }, [this.createFrom]),
        this.nameField,
        small(w.t("br.createHint")),
        el("ui-row", { gap: 2, justify: "end" }, [
          el("ui-button", { emphasis: "low", size: "small" }, [w.t("br.cancel")], { press: () => { this.reset(); if (this.state) this.draw(this.state); } }),
          el("ui-button", { tone: "primary", size: "small" }, [w.t("br.createGo")], { press: () => this.submit() }),
        ]),
      ]),
    ]);
  }
}
