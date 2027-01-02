// The right-click menu of a conversation's pill, as data (ui/lib/contextMenu.ts draws it): Open in
// browser and Copy link when the item has an address, then one entry per action of its plugin.
// Pure: what each entry does is handed in, so the tests read the entries alone.

import type { MetaItem } from "@bindings/MetaItem";
import { cmt } from "../../state/conversationMetaStrings";
import { SEPARATOR, type MenuEntry } from "../lib/contextMenu";

/** What an entry does: the shell's own (opening, copying) and the plugin's actions. */
export interface MetaHandlers {
  open: (url: string) => void;
  copy: (url: string) => void;
  /** Whether the plugin offers the command now. */
  offered: (command: string) => boolean;
  /** Runs the command an action names. */
  run: (command: string) => void;
}

/** The entries of `item`'s menu; none when it has no address and no action (the row's menu then answers). */
export function metaEntries(item: MetaItem, h: MetaHandlers): MenuEntry[] {
  const out: MenuEntry[] = [];
  const url = item.url;
  if (url !== undefined && url !== "") {
    out.push(
      { id: "meta-open", label: cmt("menu.open"), icon: "external-link", run: () => { h.open(url); } },
      { id: "meta-copy", label: cmt("menu.copy"), icon: "link", run: () => { h.copy(url); } },
    );
  }
  const actions = item.actions ?? [];
  if (out.length > 0 && actions.length > 0) out.push(SEPARATOR);
  for (const a of actions) {
    const available = h.offered(a.command);
    out.push({
      id: `meta-action-${a.id}`,
      label: a.label,
      disabled: !available,
      ...(available ? {} : { detail: cmt("menu.unavailable", { plugin: item.plugin }) }),
      run: () => { h.run(a.command); },
    });
  }
  return out;
}
