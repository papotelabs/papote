// What the window draws in place of a page, each a `ui-empty` (the same states as every tab, and
// under the strip it makes the shell lay the view out edge to edge, as a loaded page: nothing
// jumps): the new-tab page with the recent sites, and a page that did not load. The address is
// typed in the toolbar's bar, the only one. Agents' pages are not listed: they are open as tabs.

import { el, insert, remove, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { keyedChildren, type Keyed } from "./keyed.ts";
import { loadWords, type LoadProblem } from "./loadError.ts";
import { hostOf } from "./model.ts";
import { allowedHostsHref } from "./netError.ts";
import type { Words } from "./strings.ts";

/** A recent site: its host, and the address the chip opens. */
export interface Site {
  host: string;
  url: string;
}

/** The new-tab page: `node` once, then `draw` for each change of the sites. */
export interface NewTabPage {
  node: ElementNode<"ui-empty">;
  /** The records that bring the page to `sites`; `unread`: the kept sites could not be read, so none listed is not "none". */
  draw(sites: readonly Site[], unread: boolean): MutationRecord[];
}

/**
 * The new-tab page, in the words `w`; `open` gets the site chosen, `forget` the host to remove. Its
 * nodes stay while it is shown: a site that came or went is the only one inserted or removed, so the
 * others keep their focus.
 */
export function newTabPage(w: Words, open: (address: string) => void, forget: (host: string) => void): NewTabPage {
  const urls = new Map<string, string>();
  const stack = el("ui-stack", { gap: 3, align: "center" }, [el("ui-text", { emphasis: "low", size: "small" }, [w.t("ntAgents")])]);
  const node = el("ui-empty", { icon: "globe", title: w.t("ntTitle"), text: w.t("ntNoRecent") }, [stack]);
  let text = "ntNoRecent";
  /** The heading and the row of sites, first in the stack while there are sites. */
  let recent: Keyed<Site> | null = null;
  const row = (site: Site) => el("ui-row", { gap: 0 }, [
    el("ui-chip", { icon: "globe", label: site.host }, [], { press: () => { open(urls.get(site.host) ?? site.url); } }),
    el("ui-icon-button", { icon: "x", size: "small", label: w.t("ntRemove", { host: site.host }) }, [], { press: () => { forget(site.host); } }),
  ]);
  return {
    node,
    draw(sites, unread) {
      const out: MutationRecord[] = [];
      for (const site of sites) urls.set(site.host, site.url);
      if (sites.length === 0 && recent !== null) {
        out.push(remove(stack, 1), remove(stack, 0));
        recent = null;
      }
      if (sites.length > 0) {
        if (recent === null) {
          const box = el("ui-row", { gap: 3, wrap: true });
          out.push(insert(stack, 0, el("ui-heading", { level: 3, emphasis: "low" }, [w.t("ntRecent")])), insert(stack, 1, box));
          recent = keyedChildren<Site>(box, 0, { key: (s) => s.host, make: row, update: () => [] });
        }
        recent.draw(out, sites);
      }
      const next = sites.length > 0 ? "ntText" : unread ? "ntUnread" : "ntNoRecent";
      if (next !== text) {
        text = next;
        out.push(setProp(node, "text", w.t(next)));
      }
      return out;
    },
  };
}

/**
 * A page that did not load: what happened and what to do, Retry (`null` on an agent's tab, which the
 * person does not drive), and the engine's code as a detail. A host Papote blocked also links to the
 * setting that allows it.
 */
export function errorPage(w: Words, problem: LoadProblem, retry: (() => void) | null): ElementNode<"ui-empty"> {
  const host = hostOf(problem.url) || w.t("errThisSite");
  const key = loadWords(problem.code);
  return el("ui-empty", { icon: "triangle-alert", title: w.t("errTitle"), text: w.t(key, { host }) }, [
    el("ui-stack", { gap: 3, align: "center" }, [
      ...(retry === null ? [] : [el("ui-button", { icon: "refresh-cw" }, [w.t("retry")], { press: retry })]),
      ...(key === "errBlocked" ? [el("ui-link", { href: allowedHostsHref() }, [w.t("errBlockedLink")])] : []),
      el("ui-text", { emphasis: "low", size: "small" }, [w.t("errCode", { code: problem.code })]),
    ]),
  ]);
}
