// What the window draws in place of a page, each a `ui-empty` (the same states as every tab, and
// under the strip it makes the shell lay the view out edge to edge, as a loaded page: nothing
// jumps): the new-tab page with the recent sites, and a page that did not load. The address is
// typed in the toolbar's bar, the only one. Agents' pages are not listed: they are open as tabs.

import { el, type ElementNode } from "@papote/plugin/view";
import { loadWords, type LoadProblem } from "./loadError.ts";
import { hostOf } from "./model.ts";
import { allowedHostsHref } from "./netError.ts";
import type { Words } from "./strings.ts";

/** The new-tab page, built fresh each time the sites change; `open` gets the site chosen, `forget` the host to remove. */
export function newTabPage(w: Words, sites: readonly { host: string; url: string }[], open: (address: string) => void, forget: (host: string) => void): ElementNode<"ui-empty"> {
  const rows = sites.map((site) => el("ui-row", { gap: 0 }, [
    el("ui-chip", { icon: "globe", label: site.host }, [], { press: () => { open(site.url); } }),
    el("ui-icon-button", { icon: "x", size: "small", label: w.t("ntRemove", { host: site.host }) }, [], { press: () => { forget(site.host); } }),
  ]));
  const recent = rows.length > 0 ? [el("ui-heading", { level: 3, emphasis: "low" }, [w.t("ntRecent")]), el("ui-row", { gap: 3, wrap: true }, rows)] : [];
  return el("ui-empty", { icon: "globe", title: w.t("ntTitle"), text: w.t(rows.length > 0 ? "ntText" : "ntNoRecent") }, [
    el("ui-stack", { gap: 3, align: "center" }, [...recent, el("ui-text", { emphasis: "low", size: "small" }, [w.t("ntAgents")])]),
  ]);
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
