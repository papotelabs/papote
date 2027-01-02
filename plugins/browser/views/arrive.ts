// The Browser tab's address query (tab.ts), read at the start and at each new context:
// - `?open=<url>` with the shell's `clickedLink` (model.ts `clickedOpen`): a web link the person
//   clicked in Papote, which loads at once in a tab of theirs (clicks.ts);
// - `?open=<url>` without it: a `browser:` link's ask, which goes in the bar and opens only on the
//   person's Enter. It is never kept (keptTabs.ts): the link may come from a secret conversation.
//   A restart's address may still read `?open=` with no click: it only fills the bar, so a page
//   restored through the kept session is never opened twice;
// - `?agent=<conversation>`: a `browser:agent:` link's ask for that agent's page. It waits for a
//   good read of the list (a failed one keeps it for the next); a newer link and the person's own
//   choice of a tab win over it; an agent with no page is said, also for a link that opens the tab;
// - `?agent=<conversation>&kept=1`: the agent's page the view shows, written by the view itself
//   (a tab chosen in the strip, or a link's ask once shown), so a tab switch or a restart shows it
//   again. It is no link's ask: a page gone since falls back to the person's tab, unsaid.
// `?open=` is cleared at once, so a reload asks nothing.

import { navigate } from "@papote/plugin/view";
import { clickedOpen, linkAsk } from "./model.ts";
import type { Tabs } from "./tabsModel.ts";

/** What an agent's page asked for does to the window. */
export interface AgentAskDeps {
  tabs(): Tabs | null;
  /** Shows the agent's page of `conversation`, and draws. */
  show(conversation: string): void;
  /** Says the agent a link names has no page, and draws. */
  missing(): void;
}

/** The agent's page shown, in the address; and the one a link (or the address kept from before) asked for, shown at the next good read of the list. */
export function agentAsk(d: AgentAskDeps) {
  let asked: { conversation: string; quiet: boolean } | null = null;
  /** Puts the agent's page shown in the address (`null`: the person's own tab), marked as the view's own, so a return shows it again. */
  const address = (conversation: string | null): void => { navigate({ query: conversation === null ? {} : { agent: conversation, kept: "1" }, replace: true }); };
  return {
    address,
    /** Asks for `conversation`'s page; `quiet`: the address kept from before, whose page gone is not said. */
    ask(conversation: string, quiet: boolean): void { asked = { conversation, quiet }; },
    /** A newer link, or the person's own choice, wins over the ask. */
    drop(): void { asked = null; },
    /** After a good read: the page shown (a link's ask becomes the address kept), or gone (the address cleared, said for a link). */
    settle(): void {
      const a = asked;
      if (a === null) return;
      asked = null;
      if (d.tabs()?.tabs.some((t) => t.id === a.conversation && t.agent !== null)) {
        if (!a.quiet) address(a.conversation);
        return d.show(a.conversation);
      }
      navigate({ query: {}, replace: true });
      if (!a.quiet) d.missing();
    },
  };
}

/** What an arrival does to the window. */
export interface ArriveDeps {
  /** Reads the list (tab.ts `refresh`, which settles the agent's ask on a good read). */
  refresh(): Promise<unknown>;
  agent: ReturnType<typeof agentAsk>;
  /** Leaves any agent's page and puts `url` in the person's bar, waiting for Enter. */
  offer(url: string): void;
  /** Leaves any agent's page and loads the clicked `url` (clicks.ts). */
  clicked(url: string): Promise<void>;
}

/** Reads the query of `context`: the view's first, or a later one. */
export async function arrive(context: Record<string, unknown>, d: ArriveDeps): Promise<void> {
  const raw = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const query = Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === "string"));
  const ask = linkAsk(query);
  if (ask === null) return;
  if (ask.kind === "open") {
    navigate({ query: {}, replace: true });
    d.agent.drop(); // the newer link wins over an agent's page asked for before
    if (clickedOpen(context, query)) return d.clicked(ask.url);
    d.offer(ask.url);
    return;
  }
  d.agent.ask(ask.conversation, query.kept === "1");
  await d.refresh();
}
