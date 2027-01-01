// The Browser tab's address query (tab.ts), read at the start and at each new context:
// - `?open=<url>` with the shell's `clickedLink` (model.ts `clickedOpen`): a web link the person
//   clicked in Papote, which loads at once in a tab of theirs (clicks.ts);
// - `?open=<url>` without it: a `browser:` link's ask, which goes in the bar and opens only on the
//   person's Enter. It is never kept (keptTabs.ts): the link may come from a secret conversation.
//   A restart's address may still read `?open=` with no click: it only fills the bar, so a page
//   restored through the kept session is never opened twice;
// - `?agent=<conversation>`: the agent's page shown (a link's, or the address kept from before).
// `?open=` is cleared at once, so a reload asks nothing. An agent's page gone since falls back to
// the person's tab, said only for a link that came after the start.

import { navigate } from "@papote/plugin/view";
import { clickedOpen, linkAsk } from "./model.ts";
import type { Tabs } from "./tabsModel.ts";

/** What an arrival does to the window. */
export interface ArriveDeps {
  tabs(): Tabs | null;
  refresh(): Promise<void>;
  /** Shows the agent's page of `conversation`. */
  showAgent(conversation: string): void;
  /** Leaves any agent's page and puts `url` in the person's bar, waiting for Enter. */
  offer(url: string): void;
  /** Leaves any agent's page and loads the clicked `url` (clicks.ts). */
  clicked(url: string): Promise<void>;
  /** Says the agent a later link names has no page. */
  noAgentPage(): void;
}

/** Reads the query of `context` (`atStart`: the view's first, which may be the address kept from before). */
export async function arrive(context: Record<string, unknown>, d: ArriveDeps, atStart = false): Promise<void> {
  const raw = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const query = Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === "string"));
  const ask = linkAsk(query);
  if (ask === null) return;
  if (ask.kind === "open") {
    navigate({ query: {}, replace: true });
    if (clickedOpen(context, query)) return d.clicked(ask.url);
    d.offer(ask.url);
    return;
  }
  await d.refresh();
  if (d.tabs()?.tabs.some((t) => t.id === ask.conversation && t.agent !== null)) {
    d.showAgent(ask.conversation);
    return;
  }
  navigate({ query: {}, replace: true });
  if (!atStart) d.noAgentPage();
}
