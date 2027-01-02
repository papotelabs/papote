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

/** What opening a tab's page again needs of the window (tab.ts). */
export interface Reopening {
  /** The number of tab `id`'s latest call (tabStates.ts `lastRun`): a call made meanwhile is newer than the question. */
  runs(id: string): number;
  /** Whether tab `id` is still the one shown, with no call running and nothing typed in its bar. */
  ready(id: string): boolean;
  /** Opens tab `tab`'s address again. */
  open(tab: Tab): void;
  /** Draws the window: the core's answer changed nothing else. */
  draw(): void;
}

/** The tabs whose page is not open, as their streams and the list tell, those asked about now, and those already opened again for it. */
export function closedPages(window: Reopening): {
  /** The shown tab `id`'s stream said whether its page is open (`undefined`: no tab shown, nothing to keep). */
  live(id: string | undefined, live: boolean): void;
  /** Whether tab `tab`'s page is not open: the person's, with an address, its stream or the list says so. */
  shut(tab: Tab | undefined): tab is Tab;
  /** Whether the shown tab `tab` (state `s`) is to be asked about now: once until its page is seen open, one question at a time, never over a call, a typed text or a refusal. */
  reopen(tab: Tab | undefined, s: TabState): tab is Tab;
  /** The question about tab `id` ended: `opened`, its address was opened again (once until its page is seen open); else it may be asked again. */
  settle(id: string, opened: boolean): void;
  /** Whether the core, asked now, says the page of tab `id` is not open; a page that is open is no longer counted as closed. */
  confirmed(id: string): Promise<boolean>;
  /**
   * The shown tab `tab` (state `s`) whose page is not open opens its address again once the core
   * confirms it (`confirmed`), if it is still shown and ready and no call of it began meanwhile (a
   * newer open, which the old address must not replace); else it is asked again when shown next.
   */
  restore(tab: Tab | undefined, s: TabState): void;
  /** Keeps only the tabs of `ids` (the others closed). */
  only(ids: ReadonlySet<string>): void;
} {
  const shut = new Set<string>();
  const asking = new Set<string>();
  const tried = new Set<string>();
  const isShut = (tab: Tab | undefined): tab is Tab => tab !== undefined && tab.agent === null && !isNewTab(tab) && (tab.closed || shut.has(tab.id));
  const pages: ReturnType<typeof closedPages> = {
    live: (id, live) => {
      if (id === undefined) return;
      if (live) {
        shut.delete(id);
        tried.delete(id);
      } else shut.add(id);
    },
    shut: isShut,
    reopen: (tab, s): tab is Tab => {
      if (!isShut(tab) || asking.has(tab.id) || tried.has(tab.id) || tab.loadError !== null || s.busy || s.editing || s.refused !== null) return false;
      asking.add(tab.id);
      return true;
    },
    settle: (id, opened) => {
      asking.delete(id);
      if (opened) tried.add(id);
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
    restore: (tab, s) => {
      if (!pages.reopen(tab, s)) return;
      const runs = window.runs(tab.id);
      void pages.confirmed(tab.id).then((gone) => {
        const open = gone && window.runs(tab.id) === runs && window.ready(tab.id);
        pages.settle(tab.id, open);
        if (open) window.open(tab);
        else window.draw();
      });
    },
    only: (ids) => {
      for (const set of [shut, asking, tried]) for (const id of [...set]) if (!ids.has(id)) set.delete(id);
    },
  };
  return pages;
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
