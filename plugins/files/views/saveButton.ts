// The Save button of the file pane (filePane.ts): one node while it is shown, only its `disabled`
// set after that, so the keyboard focus on it survives a mark changing (the SDK's `ui-button`
// keeps a focused button focused while it turns disabled).

import { el, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { Box } from "./box.ts";

export class SaveButton {
  /** Holds the button while it is shown. */
  readonly box = new Box();
  private button: ElementNode<"ui-button"> | null = null;
  /** The `disabled` the button was given last. */
  private drawn = true;

  /**
   * The records for the button: none shown (`show` false), `disabled` set on the one shown, or a
   * new one (none yet, or `rebuild`: the words changed).
   */
  records(show: boolean, disabled: boolean, label: string, press: () => void, rebuild = false): MutationRecord[] {
    const had = this.button !== null;
    if (!show) {
      this.button = null;
      return had ? this.box.fill(null) : [];
    }
    if (this.button && !rebuild) {
      if (disabled === this.drawn) return [];
      this.drawn = disabled;
      return [setProp(this.button, "disabled", disabled)];
    }
    this.drawn = disabled;
    this.button = el("ui-button", { size: "small", icon: "save", disabled }, [label], { press });
    return this.box.fill(this.button);
  }
}
