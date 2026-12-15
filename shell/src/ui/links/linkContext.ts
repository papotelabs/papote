// Where the links drawn below resolve, and the asking of them. No markup here, so it is tested
// without a page; LinkChip.tsx re-exports it.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createContext, createEffect, onCleanup, useContext, type Accessor } from "solid-js";
import { isConversationScheme } from "../../state/conversationLink";
import { linkCache } from "../../state/links";
import { isShowScheme } from "../../state/showLink";

/** Where links drawn below resolve: the workspace, the conversation that wrote them, its plugins. */
export interface LinkScope {
  workspace: Accessor<string | null>;
  conversation: Accessor<string | null>;
  plugins: Accessor<PluginsSnapshot | undefined>;
}

const NO_SCOPE: LinkScope = { workspace: () => null, conversation: () => null, plugins: () => undefined };
export const LinkScopeContext = createContext<LinkScope>(NO_SCOPE);
export const useLinkScope = (): LinkScope => useContext(LinkScopeContext);

/**
 * Asks the links `links` reads in the scope's workspace, and again whenever one is dropped from
 * the cache (`link.changed`, a plugin removed or added). Calls in one tick share one request.
 */
export function useLinkResolution(links: Accessor<readonly string[]>, cache: Pick<typeof linkCache, "get" | "resolve" | "retain"> = linkCache): void {
  const scope = useLinkScope();
  createEffect(() => {
    const ws = scope.workspace();
    if (ws === null) return;
    // A `show:` or `conversation:` link is the shell's own (state/showLink.ts,
    // state/conversationLink.ts): no owner is asked for it.
    const asked = links().filter((l) => !isShowScheme(l) && !isConversationScheme(l));
    // Held while drawn here, so the cache does not drop them as idle.
    onCleanup(cache.retain(ws, asked));
    const missing = asked.filter((l) => cache.get(ws, l) === undefined);
    if (missing.length > 0) void cache.resolve(ws, missing, scope.conversation());
  });
}
