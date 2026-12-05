// The scope links below resolve in: a workspace, the conversation that wrote them, and its
// plugins, watched so the cache drops a removed plugin's entries (and the `no-owner` ones when a
// plugin is added); watching them also brings the workspace's `link.changed` notifications.
// Without a conversation of its own (a plugin's view), it keeps the one of the scope it is in,
// so a plugin's card in a conversation resolves its links as the conversation's messages do.

import { createEffect, on, type JSX } from "solid-js";
import { linkCache } from "../../state/links";
import { pluginList, usePlugins } from "../../state/plugins";
import { LinkScopeContext, useLinkScope, type LinkScope } from "./LinkChip";

export function LinkScopeProvider(props: { workspace: string | null; conversation: string | null; children: JSX.Element }) {
  const outer = useLinkScope();
  const plugins = usePlugins(() => props.workspace);
  const ids = () => {
    const p = plugins();
    return p.status === "ready" ? new Set(pluginList(p.data).map((v) => v.id)) : null;
  };
  createEffect(on(ids, (now, before) => {
    const ws = props.workspace;
    if (now === null || ws === null) return;
    const came = before !== undefined && before !== null && [...now].some((id) => !before.has(id));
    linkCache.pluginsAre(ws, now, came);
  }));
  const scope: LinkScope = {
    workspace: () => props.workspace,
    conversation: () => props.conversation ?? (outer.workspace() === props.workspace ? outer.conversation() : null),
    plugins: () => { const p = plugins(); return p.status === "ready" ? p.data : undefined; },
  };
  return <LinkScopeContext.Provider value={scope}>{props.children}</LinkScopeContext.Provider>;
}
