// Links a plugin's scheme owns (`file:` and the rest), for the chips of messages, cards and
// views: the session's cache wired to the socket, and what a click on a chip does (wiki: Core
// slot handlers, "shell.link"; URL format, "How links resolve"). Components read `linkCache`.

import type { LinkFailure } from "@bindings/LinkFailure";
import type { LinkTarget } from "@bindings/LinkTarget";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { ResolvedLink } from "@bindings/ResolvedLink";
import { connection } from "./client";
import { createLinkCache, followConnection } from "./linkCache";
import { linkScheme } from "./linkText";
import { joinNames, pcs } from "./pluginCountStrings";
import { pluginList, pluginTabs } from "../plugins/slots";
import { currentSearch, navigate } from "./router";
import { keepConversation, marketplaceHref, storeHref, workspaceHref } from "./routes";
import { statusLinkRoute } from "./statusLink";
import { toasts } from "./toasts";
import { queryWithDrawings } from "../ui/lib/diagrams/drawingRoot";

export const linkCache = createLinkCache((params) => connection.request("link.resolve", params));
followConnection(linkCache, connection);

/** How long a target stays ringed, and how long the shell waits for it to be drawn. */
export const RING_MS = 2400;
export const RING_WAIT_MS = 3000;

export { keepConversation };

/** The selector that finds a target the shell rings; null for lines, which the owner's view rings from its route. */
export function ringSelector(target: LinkTarget | undefined): string | null {
  if (!target) return null;
  if ("selector" in target) return target.selector;
  if ("heading" in target) return `[id="${CSS.escape(target.heading)}"]`;
  return null;
}

/** The durations a section grows open in (DISCLOSURE, ui/lib/look.ts). */
const PANEL_DURATIONS = ["--panel-dur", "--panel-fade"];

/** Opens a section with no growing: while it grows, what is in it has no place to scroll to yet. */
function openAtOnce(section: HTMLDetailsElement): void {
  if (section.open) return;
  for (const name of PANEL_DURATIONS) section.style.setProperty(name, "0s");
  section.open = true;
  // Laid out open, now: the durations put back would otherwise apply to this opening too.
  section.getBoundingClientRect();
  for (const name of PANEL_DURATIONS) section.style.removeProperty(name);
}

/**
 * Rings what `selector` finds in the work area (or under `root`, an element's id; null: the whole
 * document) once it is drawn, within RING_WAIT_MS, inside its drawings too (their shadow roots:
 * ui/lib/diagrams/drawingRoot.ts), opening the collapsed sections (`<details>`) around it. An
 * element still ringed is left as it is, so two callers ringing it (a `show:` link and Settings'
 * own fragment) ring it once. `onMissing` hears that nothing was found in time; a selector that
 * does not parse finds nothing.
 */
export function ring(selector: string, root: string | null = "work-area", onMissing?: () => void): void {
  const find = (): Element | null => {
    try {
      return queryWithDrawings((root === null ? null : document.getElementById(root)) ?? document.body, selector);
    } catch {
      return null;
    }
  };
  const mark = (el: Element) => {
    // Every element a page holds (HTML, SVG, MathML) has a dataset; one of another namespace is only scrolled to.
    const data = el instanceof HTMLElement || el instanceof SVGElement || el instanceof MathMLElement ? el.dataset : null;
    if (data?.linkRing !== undefined) return;
    for (let d = el.parentElement?.closest("details"); d; d = d.parentElement?.closest("details")) openAtOnce(d);
    if (data) data.linkRing = "";
    el.scrollIntoView({ block: "center", behavior: "smooth" });
    if (data) setTimeout(() => { delete data.linkRing; }, RING_MS);
  };
  const now = find();
  if (now) {
    mark(now);
    return;
  }
  let found = false;
  const observer = new MutationObserver(() => {
    const el = find();
    if (!el) return;
    found = true;
    observer.disconnect();
    mark(el);
  });
  // An anchor set on an element already drawn (a view's prop changed) counts as drawn.
  observer.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-anchor", "id"] });
  setTimeout(() => {
    observer.disconnect();
    if (!found) onMissing?.();
  }, RING_WAIT_MS);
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
