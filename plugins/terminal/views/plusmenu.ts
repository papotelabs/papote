// The Terminal tab's + and its menu (wiki: Terminal plugin, The Terminal tab; the mockup's
// `new-tab`): the default profile first, labelled "<name> (default)", then the other detected
// ones, then the person's custom ones, then **Custom profiles…**, which opens their dialog.

import { el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { menuProfiles, type Profile } from "./model.ts";
import type { Strings } from "./strings.ts";

export interface PlusActions {
  /** A profile was picked. */
  start: (profile: string) => void;
  /** Custom profiles… was picked. */
  manage: () => void;
}

export class PlusMenu {
  readonly button: ElementNode<"ui-icon-button">;
  readonly menu: ElementNode<"ui-menu">;
  /** The menu's children drawn, to remove them before drawing anew. */
  private drawn = 0;
  private readonly words: Strings;
  private readonly actions: PlusActions;

  constructor(words: Strings, actions: PlusActions) {
    this.words = words;
    this.actions = actions;
    this.button = el("ui-icon-button", { icon: "plus", label: words.t("newTerminal") }, [], { press: () => { send(setProp(this.menu, "open", true)); } });
    const items = this.items([]);
    this.menu = el("ui-menu", { open: false, anchor: this.button.id, label: words.t("newMenu") }, items, { close: () => { this.close(); } });
    this.drawn = items.length;
  }

  /** Draws the items anew for `profiles`. */
  set(profiles: readonly Profile[]): void {
    const items = this.items(profiles);
    const out: MutationRecord[] = [];
    for (let i = this.drawn - 1; i >= 0; i--) out.push(remove(this.menu, i));
    items.forEach((item, i) => out.push(insert(this.menu, i, item)));
    this.drawn = items.length;
    send(...out);
  }

  private items(profiles: readonly Profile[]): ElementNode[] {
    const w = this.words;
    const items: ElementNode[] = menuProfiles(profiles).map((p) =>
      el("ui-menu-item", { label: p.default ? w.t("profile.default", { name: p.name }) : p.name, icon: p.icon }, [], {
        select: () => { this.actions.start(p.id); },
      }));
    if (items.length > 0) items.push(el("ui-divider"));
    items.push(el("ui-menu-item", { label: w.t("custom.menu"), icon: "settings" }, [], {
      select: () => {
        this.close();
        this.actions.manage();
      },
    }));
    return items;
  }

  close(): void {
    send(setProp(this.menu, "open", false));
  }
}
