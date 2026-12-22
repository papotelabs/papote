// The Explorer's header actions (explorer.ts): Reveal open file, the tree's settings (a menu of
// checkable display options, treeOptions.ts) and Refresh. New file and New folder are in the
// tree's row menu.

import { el, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Strings } from "./strings.ts";
import type { TreeFilter } from "./treeOptions.ts";

/** What a press on a header button asks of the Explorer. */
export interface HeaderPresses {
  reveal(): void;
  settings(): void;
  refresh(): void;
}

/**
 * The header's actions as icon buttons (children of its toolbar), not toolbar items: the settings
 * menu anchors to a node, and a toolbar item is none. Reveal is disabled while no file is open.
 */
export class HeaderButtons {
  readonly reveal: ElementNode<"ui-icon-button">;
  readonly settings: ElementNode<"ui-icon-button">;
  readonly refresh: ElementNode<"ui-icon-button">;

  constructor(s: Strings, canReveal: boolean, presses: HeaderPresses) {
    this.reveal = el("ui-icon-button", { icon: "locate", label: s.t("revealFile"), disabled: !canReveal }, [], { press: () => { presses.reveal(); } });
    this.settings = el("ui-icon-button", { icon: "settings", label: s.t("treeSettings") }, [], { press: () => { presses.settings(); } });
    this.refresh = el("ui-icon-button", { icon: "refresh-cw", label: s.t("refreshTree") }, [], { press: () => { presses.refresh(); } });
  }

  /** The buttons in order: reveal, settings, refresh. */
  get nodes(): [ElementNode<"ui-icon-button">, ElementNode<"ui-icon-button">, ElementNode<"ui-icon-button">] {
    return [this.reveal, this.settings, this.refresh];
  }

  /** The words and the Reveal state for now. */
  records(s: Strings, canReveal: boolean): MutationRecord[] {
    return [
      setProp(this.reveal, "label", s.t("revealFile")),
      setProp(this.reveal, "disabled", !canReveal),
      setProp(this.settings, "label", s.t("treeSettings")),
      setProp(this.refresh, "label", s.t("refreshTree")),
    ];
  }
}

/** What the menu tells the Explorer. */
export interface SettingsEvents {
  /** An option was chosen: it flips. */
  toggle(key: keyof TreeFilter): void;
}

/** The settings menu, opened under the header's cog button: one checkable item per display option. */
export class SettingsMenu {
  readonly node: ElementNode<"ui-menu">;
  private readonly ignored: ElementNode<"ui-menu-item">;
  private readonly hidden: ElementNode<"ui-menu-item">;

  constructor(s: Strings, anchor: ElementNode, filter: TreeFilter, events: SettingsEvents) {
    this.ignored = el("ui-menu-item", { label: s.t("showIgnored"), checked: filter.showIgnored }, [], { select: () => { events.toggle("showIgnored"); } });
    this.hidden = el("ui-menu-item", { label: s.t("showHidden"), checked: filter.showHidden }, [], { select: () => { events.toggle("showHidden"); } });
    this.node = el("ui-menu", { open: false, anchor: anchor.id, label: s.t("treeSettings") }, [this.ignored, this.hidden], {
      // Closed by the shell (a choice, Escape, a click outside): the prop follows, or the next press would not reopen it.
      close: () => { send(setProp(this.node, "open", false)); },
    });
  }

  /** Opens the menu. */
  open(): MutationRecord[] {
    return [setProp(this.node, "open", true)];
  }

  /** The words and the checks for the options now. */
  records(s: Strings, filter: TreeFilter): MutationRecord[] {
    return [
      setProp(this.node, "label", s.t("treeSettings")),
      setProp(this.ignored, "label", s.t("showIgnored")),
      setProp(this.ignored, "checked", filter.showIgnored),
      setProp(this.hidden, "label", s.t("showHidden")),
      setProp(this.hidden, "checked", filter.showHidden),
    ];
  }
}
