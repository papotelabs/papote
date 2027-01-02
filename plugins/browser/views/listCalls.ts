// The person's actions on the tab list from the Browser tab (tab.ts): a call that answers the list
// (close, unshare…), and the activation of one of their tabs, drawn at once. Which answers apply is
// listOrder.ts's: the backend may answer them out of order (tested in test/tabRace.test.ts).

import { call } from "@papote/plugin/view";
import type { ListOrder } from "./listOrder.ts";
import { messageOf } from "./model.ts";
import type { Tabs } from "./tabsModel.ts";

export interface ListCallDeps {
  order: ListOrder;
  tabs(): Tabs | null;
  /** Takes the list as the view holds it now (a choice shown before the backend says so), and draws. */
  show(next: Tabs): void;
  /** Applies a list a call answered (tab.ts `applyTabs`). */
  apply(answer: unknown, what: string): void;
  refresh(): Promise<unknown>;
  /** Shows a call's refusal in the note. */
  failed(message: string): void;
}

export interface ListCalls {
  act(handler: string, args: Record<string, unknown>): Promise<void>;
  /** Activates the person's tab `key`, shown active at once; `before` was active. */
  activate(key: string, before: string | null): Promise<void>;
}

export function listCalls(d: ListCallDeps): ListCalls {
  /** Counts the person's choices of a tab: a refusal undoes its choice only while it is the latest. */
  let chosen = 0;

  /**
   * A call that answers the tab list, or a new tab (then the list is read again). Of overlapping
   * actions no answer is applied: each may have been computed before another acted, so the list is
   * read again once they all end.
   */
  async function act(handler: string, args: Record<string, unknown>): Promise<void> {
    const mine = d.order.begin();
    try {
      const answer = await call(handler, args);
      const apply = d.order.end(mine, true);
      if (handler === "page.tab_new" || handler === "page.tab_duplicate") await d.refresh();
      else if (apply) d.apply(answer, handler);
    } catch (error) {
      d.order.end(mine, false);
      d.failed(messageOf(error));
    }
  }

  async function activate(key: string, before: string | null): Promise<void> {
    const listed = d.tabs();
    if (listed === null) return;
    // Shown at once, before the backend (which may still answer another tab's call) says so.
    const mine = d.order.begin();
    const choice = (chosen += 1);
    d.show({ ...listed, active: key });
    try {
      const answer = await call("page.tab_activate", { tab: key });
      if (d.order.end(mine, true)) d.apply(answer, "page.tab_activate");
    } catch (error) {
      d.order.end(mine, false);
      // Refused: the tab shown before is active again, unless the person chose another since.
      const now = d.tabs();
      if (choice === chosen && now !== null && now.active === key && now.tabs.some((x) => x.id === before)) d.show({ ...now, active: before });
      d.failed(messageOf(error));
    }
  }

  return { act, activate };
}
