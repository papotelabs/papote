// What each link resolved to, for the session (wiki: Core slot handlers, "Cache and change"):
// keyed by workspace and link text, filled by `link.resolve` in batches of at most 200, dropped
// by `link.changed` and when a plugin leaves the workspace. A dropped entry that is on screen
// is asked again by the component reading it. The socket is the caller's (`request`): this is
// testable without one.

import type { LinkChangedParams } from "@bindings/LinkChangedParams";
import type { LinkFailure } from "@bindings/LinkFailure";
import type { LinkResolveParams } from "@bindings/LinkResolveParams";
import type { LinkResolveResult } from "@bindings/LinkResolveResult";
import type { ResolvedLink } from "@bindings/ResolvedLink";
import { createStore } from "solid-js/store";
import { linkScheme } from "./linkText";

export type LinkState =
  /** Asked; `ask` tells this ask's answer from an older one. */
  | { kind: "pending"; ask: number }
  | { kind: "resolved"; link: ResolvedLink }
  | { kind: "failed"; failure: LinkFailure };

/** At most this many links in one `link.resolve` (`-32602` beyond). */
export const RESOLVE_BATCH = 200;

export type ResolveRequest = (params: LinkResolveParams) => Promise<LinkResolveResult>;

const keyOf = (workspace: string, link: string) => `${workspace}\n${link}`;

/** The owner an entry came from; null for `no-owner` and for a call that failed as a whole. */
function ownerOf(state: LinkState): string | null {
  if (state.kind === "resolved") return state.link.plugin;
  if (state.kind === "failed") return state.failure.plugin ?? null;
  return null;
}

export function createLinkCache(request: ResolveRequest) {
  const [entries, setEntries] = createStore<Record<string, LinkState | undefined>>({});
  /** Replaces an entry whole (a path set would merge the old fields into the new). */
  const put = (key: string, state: LinkState | undefined) => { setEntries({ [key]: state }); };

  /** What `link` resolved to in `workspace`; undefined when never asked or dropped. Tracks. */
  const get = (workspace: string, link: string): LinkState | undefined => entries[keyOf(workspace, link)];

  /** Links waiting for the next flush, by workspace and conversation. */
  const queue = new Map<string, { workspace: string; conversation: string | null; links: string[] }>();
  let flushing: Promise<void> | null = null;
  let asks = 0;

  const ask = async (workspace: string, conversation: string | null, batch: string[], id: number): Promise<void> => {
    const params: LinkResolveParams = { workspace, links: batch };
    if (conversation !== null) params.conversation = conversation;
    let results: LinkResolveResult["results"] | null = null;
    let why = "Papote could not ask who opens this link.";
    try {
      const answer = await request(params);
      if (Array.isArray(answer.results) && answer.results.length === batch.length) results = answer.results;
      else why = "The backend answered a different number of links than it was asked.";
    } catch (error) {
      if (error instanceof Error && error.message) why = error.message;
    }
    batch.forEach((link, i) => {
      const key = keyOf(workspace, link);
      // Dropped while asked (`link.changed`), and maybe asked again since: not this answer's.
      const now = entries[key];
      if (now?.kind !== "pending" || now.ask !== id) return;
      const r = results?.[i];
      if (r === undefined) put(key, { kind: "failed", failure: { error: "unavailable", message: why, offeredBy: [] } });
      else if ("error" in r) put(key, { kind: "failed", failure: r });
      else put(key, { kind: "resolved", link: r });
    });
  };

  const flush = async (): Promise<void> => {
    await Promise.resolve();
    const groups = [...queue.values()];
    queue.clear();
    flushing = null;
    const calls: Promise<void>[] = [];
    for (const g of groups) {
      for (let i = 0; i < g.links.length; i += RESOLVE_BATCH) {
        const batch = g.links.slice(i, i + RESOLVE_BATCH);
        const id = ++asks;
        for (const l of batch) put(keyOf(g.workspace, l), { kind: "pending", ask: id });
        calls.push(ask(g.workspace, g.conversation, batch, id));
      }
    }
    await Promise.all(calls);
  };

  /**
   * Resolves those of `links` not cached nor asked yet. What is asked in the same tick (every
   * message of a page drawn at once) goes in one call per workspace and conversation, split at
   * RESOLVE_BATCH. The promise settles once their answers are in.
   */
  const resolve = (workspace: string, links: readonly string[], conversation: string | null = null): Promise<void> => {
    const wanted = [...new Set(links)].filter((l) => entries[keyOf(workspace, l)] === undefined);
    if (wanted.length === 0) return flushing ?? Promise.resolve();
    const group = `${workspace}
${conversation ?? ""}`;
    const g = queue.get(group) ?? { workspace, conversation, links: [] };
    queue.set(group, g);
    for (const l of wanted) {
      // Marked at once, so a second caller in this tick does not queue it again.
      put(keyOf(workspace, l), { kind: "pending", ask: 0 });
      g.links.push(l);
    }
    flushing ??= flush();
    return flushing;
  };

  /** Drops the entries `drop` picks (pending ones too, so their late answer is ignored). */
  const dropWhere = (drop: (workspace: string, link: string, state: LinkState) => boolean) => {
    for (const key of Object.keys(entries)) {
      const state = entries[key];
      const cut = key.indexOf("\n");
      if (state === undefined || cut < 0) continue;
      if (drop(key.slice(0, cut), key.slice(cut + 1), state)) put(key, undefined);
    }
  };

  /**
   * `link.changed`: `links` drops those, `schemes` every entry of those schemes, neither every
   * entry of the plugin; both, both. Only the plugin's own entries, and those of its schemes
   * that no one opened (they may be its now).
   */
  const changed = (change: LinkChangedParams) => {
    const links = new Set(change.links ?? []);
    const schemes = new Set((change.schemes ?? []).map((s) => s.toLowerCase()));
    const all = links.size === 0 && schemes.size === 0;
    dropWhere((workspace, link, state) => {
      if (workspace !== change.workspace) return false;
      const owner = ownerOf(state);
      if (owner !== null && owner !== change.plugin) return false;
      if (all) return owner === change.plugin;
      if (links.has(link)) return true;
      const scheme = linkScheme(link);
      return scheme !== null && schemes.has(scheme);
    });
  };

  /**
   * The workspace's added plugins are now `present`: entries of a plugin gone are dropped, and
   * every `no-owner` entry when a plugin came, since it may open the scheme.
   */
  const pluginsAre = (workspace: string, present: ReadonlySet<string>, cameAny: boolean) => {
    dropWhere((ws, _link, state) => {
      if (ws !== workspace) return false;
      const owner = ownerOf(state);
      if (owner !== null) return !present.has(owner);
      return cameAny && state.kind === "failed" && state.failure.error === "no-owner";
    });
  };

  return { get, resolve, changed, pluginsAre };
}

export type LinkCache = ReturnType<typeof createLinkCache>;
