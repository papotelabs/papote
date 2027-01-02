// A tab of the person's whose page is not open in the engine (tested in test/closedPage.test.ts):
// the engine stopped after its idle time, or crashed, and its pages went with it, while the core
// keeps the tab with the address and title last read of it (crates/papote-browser: `Slot::closed`,
// `Tabs::last_seen`). The stream then says its page is not open (`ui-browser`'s `live` false), and
// the core's list says `closed` until a call of the tab hears that the page closed. Reload and
// Back would only hear that: as a browser restores its tabs, a tab shown whose page is not open
// opens its address again, once until its page is seen open (so a failing open never loops), and
// Reload opens it too. The stream names no tab: its word may come late, for the tab shown before,
// so the core is asked about that very tab first (`confirmed`): a page that is open is never loaded
// again, which would lose what the person typed in it. The bar shows no site mark for a page that is not on screen.

import { call } from "@papote/plugin/view";
import type { History, TabState } from "./model.ts";
import { messageOf } from "./model.ts";
import { openedHistory } from "./openRecord.ts";
import { isNewTab, type Tab } from "./tabsModel.ts";

/** What the core answers a call of a tab whose page closed (slot.rs `closed_message`, then `page`). */
const CLOSED = /the page has closed|no page is open/;

/** Whether `message` is the core's answer to a call of a tab whose page is not open. */
export const isClosedFailure = (message: string): boolean => CLOSED.test(message);

/** The tabs whose page is not open, as their streams and the list tell, and those already opened again for it. */
export function closedPages(): {
  /** The shown tab `id`'s stream said whether its page is open (`undefined`: no tab shown, nothing to keep). */
  live(id: string | undefined, live: boolean): void;
  /** Whether tab `tab`'s page is not open: the person's, with an address, its stream or the list says so. */
  shut(tab: Tab | undefined): tab is Tab;
  /** Whether the shown tab `tab` (state `s`) is to open its address again now: once until its page is seen open, never over a call, a typed text or a refusal. */
  reopen(tab: Tab | undefined, s: TabState): tab is Tab;
  /** Whether the core, asked now, says the page of tab `id` is not open; a page that is open is no longer counted as closed. */
  confirmed(id: string): Promise<boolean>;
  /** Keeps only the tabs of `ids` (the others closed). */
  only(ids: ReadonlySet<string>): void;
} {
  const shut = new Set<string>();
  const tried = new Set<string>();
  const isShut = (tab: Tab | undefined): tab is Tab => tab !== undefined && tab.agent === null && !isNewTab(tab) && (tab.closed || shut.has(tab.id));
  return {
    live: (id, live) => {
      if (id === undefined) return;
      if (live) {
        shut.delete(id);
        tried.delete(id);
      } else shut.add(id);
    },
    shut: isShut,
    reopen: (tab, s): tab is Tab => {
      if (!isShut(tab) || tried.has(tab.id) || tab.loadError !== null || s.busy || s.editing || s.refused !== null) return false;
      tried.add(tab.id);
      return true;
    },
    confirmed: async (id) => {
      try {
        await call<History>("page.history", { tab: id });
      } catch (error) {
        return isClosedFailure(messageOf(error));
      }
      shut.delete(id);
      tried.delete(id);
      return false;
    },
    only: (ids) => {
      for (const set of [shut, tried]) for (const id of [...set]) if (!ids.has(id)) set.delete(id);
    },
  };
}

/**
 * A navigation's failure `error` on tab `tab`: for Reload (`reloading`), when the core says the
 * tab's page is not open, its address is opened instead (where it went after); any other failure,
 * or another navigation's, is the call's own.
 */
export async function openIfClosed(error: unknown, tab: Tab, reloading: boolean): Promise<History | null> {
  if (!reloading || !isClosedFailure(messageOf(error))) throw error;
  await call("page.open", { url: tab.url, tab: tab.id });
  return openedHistory(tab.id);
}
