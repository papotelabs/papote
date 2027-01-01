// The right-click menu of a tab (mockup 2a): Reload, Duplicate, Share with an agent…, Stop
// sharing, Close, Close other tabs. Built fresh each time it opens.

import { el, type ElementNode } from "@papote/plugin/view";
import { stopSharingSeveral } from "./banner.ts";
import type { Words } from "./strings.ts";
import type { Tab, Tabs } from "./tabsModel.ts";

export type TabAction = "reload" | "duplicate" | "share" | "unshare" | "close" | "closeOthers";

/** What a menu's action needs from the window. */
export interface TabActionDeps {
  reload(id: string): Promise<void>;
  /** A call that answers the tab list (tab.ts `act`). */
  act(handler: string, args: Record<string, unknown>): Promise<void>;
  share(t: Tab): Promise<void>;
  tabs(): Tabs | null;
}

/** Does `action` of the menu on tab `t`. Close other tabs closes the person's others, one at a time, and activates `t`. */
export async function runTabAction(t: Tab, action: TabAction, d: TabActionDeps): Promise<void> {
  if (action === "reload") await d.reload(t.id);
  else if (action === "duplicate") await d.act("page.tab_duplicate", { tab: t.id });
  else if (action === "share") await d.share(t);
  else if (action === "unshare") await d.act("page.unshare", { tab: t.id });
  else if (action === "close") await d.act("page.tab_close", { tab: t.id });
  else {
    for (const other of d.tabs()?.tabs ?? []) if (other.agent === null && other.id !== t.id) await d.act("page.tab_close", { tab: other.id });
    if (t.agent === null && d.tabs()?.active !== t.id) await d.act("page.tab_activate", { tab: t.id });
  }
}

export interface TabMenuOptions {
  w: Words;
  tab: Tab;
  /** How many other tabs the person has open. */
  others: number;
  /** Where it opens: at the pointer, or under the node `anchor` names (the toolbar's ⋮). */
  place: { x: number; y: number } | { anchor: string };
  choose: (action: TabAction) => void;
  close: () => void;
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
    item("closeOthers", "mCloseOthers", "x", { disabled: o.others < 1 }),
  ];
  const where = "anchor" in o.place ? { anchor: o.place.anchor } : { at: o.place };
  return el("ui-menu", { open: true, ...where, label: w.t("menu") }, entries, { close: () => { o.close(); } });
}
