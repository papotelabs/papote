// The right-click menu of a tab (mockup 2a): Reload, Duplicate, Share with an agent…, Stop
// sharing, Close, Close your other tabs. Built fresh each time it opens.

import { el, type ElementNode } from "@papote/plugin/view";
import { stopSharingSeveral } from "./banner.ts";
import type { Words } from "./strings.ts";
import type { Tab, Tabs } from "./tabsModel.ts";

export type TabAction = "reload" | "duplicate" | "share" | "unshare" | "close" | "closeOthers";

export interface TabMenuOptions {
  w: Words;
  tab: Tab;
  /** How many other tabs of the person's are open (agents' pages not counted: Close your other tabs keeps them). */
  others: number;
  /** Where it opens: at the pointer, or under the node `anchor` names (the toolbar's ⋮). */
  place: { x: number; y: number } | { anchor: string };
  choose: (action: TabAction) => void;
  close: () => void;
}

/** What the menu's choices do, in the window (tab.ts). */
export interface MenuDeps {
  tabs(): Tabs | null;
  /** Reloads tab `id`, as its own call. */
  reload(id: string): Promise<void>;
  /** A call that answers the tab list. */
  act(handler: string, args: Record<string, unknown>): Promise<void>;
  /** Opens the share dialog for the tab. */
  share(tab: Tab): Promise<void>;
}

/** Does what the person chose in tab `t`'s menu. */
export async function chooseAction(t: Tab, action: TabAction, d: MenuDeps): Promise<void> {
  if (action === "reload") await d.reload(t.id);
  else if (action === "duplicate") await d.act("page.tab_duplicate", { tab: t.id });
  else if (action === "share") await d.share(t);
  else if (action === "unshare") await d.act("page.unshare", { tab: t.id });
  else if (action === "close") await d.act("page.tab_close", { tab: t.id });
  else if (t.agent === null) {
    // Close your other tabs, from one of the person's (the menu has it off on an agent's page, where it would close them all): the agents' pages stay.
    for (const other of d.tabs()?.tabs ?? []) if (other.agent === null && other.id !== t.id) await d.act("page.tab_close", { tab: other.id });
    if (d.tabs()?.active !== t.id) await d.act("page.tab_activate", { tab: t.id });
  }
}

/** Whether the tab can be shared: the person's, on a web page. */
export function shareable(tab: Tab): boolean {
  return tab.agent === null && /^https?:\/\//i.test(tab.url);
}

/** The menu, open at the pointer. An agent's page can only be closed: it is the agent's to drive. */
export function tabMenu(o: TabMenuOptions): ElementNode<"ui-menu"> {
  const { w, tab } = o;
  const own = tab.agent === null;
  const item = (action: TabAction, label: Parameters<Words["t"]>[0] | { text: string }, icon: string, extra: { disabled?: boolean; danger?: boolean } = {}) =>
    el("ui-menu-item", { label: typeof label === "string" ? w.t(label) : label.text, icon, ...extra }, [], { select: () => { o.choose(action); } });
  // Stop sharing ends every share: with several, it says so, as the banner's button does.
  const stop = tab.shares.length > 1 ? { text: stopSharingSeveral(tab.shares.length, w) } : "mStopShare";
  const entries = [
    item("reload", "mReload", "rotate-cw", { disabled: !own || tab.closed }),
    item("duplicate", "mDuplicate", "copy", { disabled: !own }),
    el("ui-divider"),
    item("share", "mShare", "share-2", { disabled: !shareable(tab) }),
    ...(tab.shares.length > 0 ? [item("unshare", stop, "eye-off")] : []),
    el("ui-divider"),
    item("close", "mClose", "x"),
    // The person's other tabs only (agents' pages stay): from an agent's page it would close them all.
    item("closeOthers", "mCloseOthers", "x", { disabled: !own || o.others < 1 }),
  ];
  const where = "anchor" in o.place ? { anchor: o.place.anchor } : { at: o.place };
  return el("ui-menu", { open: true, ...where, label: w.t("menu") }, entries, { close: () => { o.close(); } });
}
