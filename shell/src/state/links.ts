// Links a plugin's scheme owns (`file:` and the rest), for the chips of messages, cards and
// views: the session's cache wired to the socket, and what a click on a chip does (wiki: Core
// slot handlers, "shell.link"; URL format, "How links resolve"). Components read `linkCache`.

import type { LinkFailure } from "@bindings/LinkFailure";
import type { LinkTarget } from "@bindings/LinkTarget";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { ResolvedLink } from "@bindings/ResolvedLink";
import { connection } from "./client";
import { createLinkCache } from "./linkCache";
import { linkScheme } from "./linkText";
import { joinNames, pcs } from "./pluginCountStrings";
import { pluginList, pluginTabs } from "../plugins/slots";
import { currentSearch, navigate } from "./router";
import { marketplaceHref, storeHref, workspaceHref } from "./routes";
import { statusLinkRoute } from "./statusLink";
import { toasts } from "./toasts";
import { queryWithDrawings } from "../ui/lib/diagrams/drawingRoot";

export const linkCache = createLinkCache((params) => connection.request("link.resolve", params));
connection.onLinkChanged((change) => { linkCache.changed(change); });

/** How long a target stays ringed, and how long the shell waits for it to be drawn. */
export const RING_MS = 2400;
export const RING_WAIT_MS = 3000;

/** `route` with the open conversation (`?c`) kept, so following a link leaves the panel as it was. */
export function keepConversation(route: string, search: string): string {
  const c = new URLSearchParams(search).get("c");
  if (!c) return route;
  const url = new URL(route, "http://papote.invalid");
  if (url.searchParams.has("c")) return route;
  url.searchParams.set("c", c);
  return `${url.pathname}${url.search.replaceAll("+", "%20")}${url.hash}`;
}

/** The selector that finds a target the shell rings; null for lines, which the owner's view rings from its route. */
export function ringSelector(target: LinkTarget | undefined): string | null {
  if (!target) return null;
  if ("selector" in target) return target.selector;
  if ("heading" in target) return `[id="${CSS.escape(target.heading)}"]`;
  return null;
}

/**
 * Rings what `selector` finds in the work area (or under `root`, an element's id) once it is drawn,
 * inside its drawings too (their shadow roots: ui/lib/diagrams/drawingRoot.ts), opening the
 * collapsed sections (`<details>`) around it; a selector that does not parse rings nothing.
 */
export function ring(selector: string, root = "work-area"): void {
  const find = (): Element | null => {
    try {
      return queryWithDrawings(document.getElementById(root) ?? document.body, selector);
    } catch {
      return null;
    }
  };
  const mark = (el: Element) => {
    for (let d = el.parentElement?.closest("details"); d; d = d.parentElement?.closest("details")) d.open = true;
    // Every element a page holds (HTML, SVG, MathML) has a dataset; one of another namespace is only scrolled to.
    const data = el instanceof HTMLElement || el instanceof SVGElement || el instanceof MathMLElement ? el.dataset : null;
    if (data) data.linkRing = "";
    el.scrollIntoView({ block: "center", behavior: "smooth" });
    if (data) setTimeout(() => { delete data.linkRing; }, RING_MS);
  };
  const now = find();
  if (now) {
    mark(now);
    return;
  }
  const observer = new MutationObserver(() => {
    const el = find();
    if (!el) return;
    observer.disconnect();
    mark(el);
  });
  observer.observe(document.body, { childList: true, subtree: true });
  setTimeout(() => { observer.disconnect(); }, RING_WAIT_MS);
}

const owner = {};

/** Goes to a resolved link's route, keeping the open conversation, and rings its target. */
export function openResolved(link: ResolvedLink): void {
  const to = statusLinkRoute(link.route);
  if (to === null) return;
  navigate(keepConversation(to, currentSearch()));
  const selector = ringSelector(link.target);
  if (selector !== null) ring(selector);
}

/** The plugin's name, as the workspace lists it; its id when it is not there. */
function nameOf(snapshot: PluginsSnapshot | undefined, plugin: string): string {
  return pluginList(snapshot).find((p) => p.id === plugin)?.name ?? plugin;
}

/**
 * Where a link that did not resolve leads: with no owner, the store page of the plugin that
 * opens it (the Marketplace, searching the scheme, when none or several do); otherwise the
 * owner's tab root, or null when it has no tab here.
 */
export function failedHref(workspace: string, link: string, failure: LinkFailure, snapshot: PluginsSnapshot | undefined): string | null {
  if (failure.error === "no-owner") {
    const only = failure.offeredBy.length === 1 ? failure.offeredBy[0] : undefined;
    return only ? storeHref(only.id, workspace) : marketplaceHref(workspace, failure.scheme ?? linkScheme(link));
  }
  const plugin = failure.plugin ?? null;
  const tab = plugin === null ? undefined : pluginTabs(snapshot, null).find((t) => t.plugin.id === plugin);
  return tab ? workspaceHref(workspace, null, tab.segment) : null;
}

/** Follows a link that did not resolve (`failedHref`); any error but `no-owner` adds a notice signed by its owner, carrying its words. */
export function openFailed(workspace: string, link: string, failure: LinkFailure, snapshot: PluginsSnapshot | undefined): void {
  const to = failedHref(workspace, link, failure, snapshot);
  if (failure.error === "no-owner") {
    if (to !== null) navigate(to);
    return;
  }
  if (to !== null) navigate(keepConversation(to, currentSearch()));
  const plugin = failure.plugin ?? null;
  const sign = plugin === null ? "Papote" : nameOf(snapshot, plugin);
  toasts.pushView(owner, `link:${link}`, sign, { text: failure.message ?? `Papote could not open ${link}.`, tone: "warning" }, null);
}

/** The tooltip of a link with no owner: the plugins that would open it, else the scheme. */
export function noOwnerText(link: string, failure: LinkFailure): string {
  const names = failure.offeredBy.map((p) => p.name ?? "");
  const scheme = failure.scheme ?? linkScheme(link) ?? "";
  if (names.length === 0) return pcs("link.noHandler", { scheme, link });
  const list = joinNames(names, "or");
  return pcs("link.add", { list, scheme, link });
}
