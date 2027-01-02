// The window's body (tab.ts): the page of the shown tab, drawn by the shell's `ui-browser`, or
// what stands in its place: the new-tab page when the tab has no address, and the plugin's own
// error page when the load failed (never the engine's, which is another product's page).

import { el, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { LoadProblem } from "./loadError.ts";
import { errorPage, newTabPage, type NewTabPage } from "./newTabPage.ts";
import type { Slot } from "./slot.ts";
import type { Words } from "./strings.ts";
import { isNewTab, pageProp, type Tab } from "./tabsModel.ts";

/** What the body is drawn from. */
export interface BodyState {
  w: Words;
  tab: Tab | undefined;
  problem: LoadProblem | null;
  /** The tab loads an address the person opened: a blank tab shows its page, not the new-tab page. */
  opening: boolean;
  sites: readonly { host: string; url: string }[];
  /** The kept recent sites could not be read (recentStore.ts): an empty list is not "none". */
  sitesUnread: boolean;
}

/** What the body tells the window. */
export interface BodyHandlers {
  open(address: string): void;
  retry(problem: LoadProblem): void;
  /** Remove a recent site. */
  forget(host: string): void;
  /** `ui-browser`'s `live`: the page's stream opened or closed. */
  live(live: boolean): void;
  /** `ui-browser`'s `error`: the stream was refused. */
  failed(message: string): void;
}

/** The body in `slot`: `draw` answers the records that bring it to the state, `again` has the next draw rebuild its words. */
export function bodyOf(slot: Slot, h: BodyHandlers): { draw(b: BodyState): MutationRecord[]; again(): void } {
  let page: ElementNode<"ui-browser"> | null = null;
  /** The new-tab page while it is shown: kept, and told each change of the sites. */
  let blank: NewTabPage | null = null;
  let key = "";
  /** Another page than the tab's own, rebuilt only when what it shows changed. */
  const stand = (next: string, node: () => ElementNode): MutationRecord[] => {
    if (next === key) return [];
    key = next;
    page = null;
    blank = null;
    return slot.set(node());
  };
  return {
    again: () => { key = ""; },
    draw({ w, tab, problem, opening, sites, sitesUnread }) {
      const person = tab === undefined || tab.agent === null;
      if (problem !== null) return stand(`error:${tab?.id ?? ""}:${JSON.stringify(problem)}`, () => errorPage(w, problem, person ? () => { h.retry(problem); } : null));
      if (isNewTab(tab) && !opening) {
        const out: MutationRecord[] = [];
        if (key !== "new" || blank === null) {
          const made = newTabPage(w, h.open, h.forget);
          out.push(...stand("new", () => made.node));
          blank = made;
        }
        out.push(...blank.draw(sites, sitesUnread));
        return out;
      }
      const out: MutationRecord[] = [];
      const label = w.t(person ? "page" : "agentPage");
      if (page === null) {
        page = el("ui-browser", { page: pageProp(tab), label }, [], { live: (e) => { h.live(e.live); }, error: (e) => { h.failed(e.message); } });
        out.push(...slot.set(page));
      }
      key = "page";
      out.push(setProp(page, "page", pageProp(tab)), setProp(page, "label", label));
      return out;
    },
  };
}
