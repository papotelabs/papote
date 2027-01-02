// A web link the person clicked in Papote (the shell's `clickedLink`, model.ts `clickedOpen`): it
// loads at once, in a tab of the person's own. The window's active tab is reused only while it is
// still the new-tab page, shared with no agent and opening nothing; else a new tab is made, which the
// core makes active. Never an agent's page, never a page the person already has.
// Tested through the tab, in test/tabClicked.test.ts.

import { messageOf } from "./model.ts";
import { blankActive, type Tabs } from "./tabsModel.ts";

export interface ClickDeps {
  /** The tab list the window last read (`null` before the first read). */
  tabs: () => Tabs | null;
  /** Reads the tab list again until a fresh one is applied (tab.ts `freshList`): `false` when none could be. */
  refresh: () => Promise<boolean>;
  /** The person's first tab, while it is being made for them (they had none): a click waits for it rather than make a second. */
  firstTab: () => Promise<void> | null;
  /** Whether a call runs in tab `id`, or an address is opening in it. */
  busy: (id: string) => boolean;
  /** `page.tab_new`: answers the new tab, or throws (the limit on tabs, no browser found). */
  newTab: () => Promise<unknown>;
  /** Shows tab `id` of the person's, activating it if the list says another is active. */
  show: (id: string) => Promise<void>;
  /** Loads `url` in tab `id`: its failure is the tab's own (a page that did not load). */
  load: (url: string, id: string) => Promise<void>;
  /** No tab could be had: the failure (`null`: the one the list shows already), the address kept in the bar. */
  failed: (url: string, message: string | null) => void;
}

const idOf = (made: unknown): string | null =>
  typeof made === "object" && made !== null && typeof (made as { id?: unknown }).id === "string" ? (made as { id: string }).id : null;

/** Opens clicked links: `open(url)` resolves once its tab is chosen and its load started. */
export function clickedLinks(deps: ClickDeps): (url: string) => Promise<void> {
  /** The addresses whose open has not answered yet: the same click arriving again (a repeated context) opens nothing more. */
  const clicking = new Set<string>();
  /** Clicks take turns choosing their tab, so two quick ones never load into the same tab; each load then runs on its own. */
  let turn: Promise<void> = Promise.resolve();

  async function tabFor(url: string): Promise<string | null> {
    if (deps.tabs() === null) await deps.refresh();
    await deps.firstTab();
    const blank = blankActive(deps.tabs(), deps.busy);
    if (blank !== undefined) return blank.id;
    let id: string | null;
    try {
      id = idOf(await deps.newTab());
    } catch (error) {
      deps.failed(url, messageOf(error));
      return null;
    }
    // A read dropped for an action pending is read again once it ends: the new tab is looked for in a fresh list.
    const fresh = await deps.refresh();
    // A list that does not hold the new tab is a failed read, which the window shows already.
    if (id === null || !fresh || !(deps.tabs()?.tabs.some((t) => t.id === id) ?? false)) {
      deps.failed(url, null);
      return null;
    }
    await deps.show(id);
    return id;
  }

  return (url) => {
    if (clicking.has(url)) return Promise.resolve();
    clicking.add(url);
    turn = turn.then(async () => {
      const id = await tabFor(url);
      if (id === null) clicking.delete(url);
      else void deps.load(url, id).finally(() => clicking.delete(url));
    }).catch(() => { clicking.delete(url); }); // the calls above show their own failures: a throw here must not stop the next click's turn
    return turn;
  };
}
