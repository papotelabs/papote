// Where a plugin view's kept elements (the shared `keep` prop, ui/lib/useKept.ts) keep their
// values: per server and workspace, then plugin and view (`<slug>/<plugin>/<slot>:<id>`). A view
// inside a conversation (a card, or a view lent into one) keeps under that conversation, so a
// secret conversation keeps nothing and a deleted one is pruned with it. A view outside any
// workspace keeps on this machine, under `view/…`, apart from the shell's own names.

import type { KeptElementScope } from "../lib/useKept";

/** The scope of a view of `plugin` mounted as `view` (`"<slot>:<id>"`). */
export function viewKeptScope(owner: { workspace: string; plugin: string; view: string }, conversation: string | null): KeptElementScope {
  const rest = `${owner.plugin}/${owner.view}`;
  if (conversation !== null && conversation !== "") return { scope: "conversation", id: `${conversation}/${rest}` };
  if (owner.workspace !== "") return { scope: "workspace", id: `${owner.workspace}/${rest}` };
  return { scope: "window", id: `view/${rest}` };
}

/** The conversation a scope keeps under, or null: a view lent inside a card's view stays in its conversation. */
export function conversationOfScope(scope: KeptElementScope | null): string | null {
  return scope?.scope === "conversation" ? (scope.id.split("/", 1)[0] ?? null) : null;
}
