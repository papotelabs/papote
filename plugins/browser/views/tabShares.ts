// The conversations the Browser tab (tab.ts) shares the person's tabs with: their titles, as
// `page.conversations` last listed them, the share dialog (tabParts.ts) and the person's upgrade of
// a reading share to control. tab.ts draws the window; this keeps what it knows of the conversations.

import { call } from "@papote/plugin/view";
import { messageOf } from "./model.ts";
import type { slot } from "./slot.ts";
import type { Words } from "./strings.ts";
import { openShareDialog } from "./tabParts.ts";
import { agentName, listFailure, readCandidates, type Candidate, type Tab, type Tabs } from "./tabsModel.ts";

/** What the sharing needs from the window; getters, as the words and the slot change after it is made. */
export interface SharesDeps {
  words(): Words;
  tabs(): Tabs | null;
  dialogSlot(): ReturnType<typeof slot>;
  applyTabs(answer: unknown, what: string): void;
  /** A call that answers the tab list (tab.ts `act`). */
  act(handler: string, args: Record<string, unknown>): Promise<void>;
}

export function tabShares(d: SharesDeps) {
  /** The conversations' titles, by id, as `page.conversations` last listed them. */
  let known: Candidate[] = [];

  const nameOf = (conversation: string): string =>
    agentName(conversation, new Map(known.map((c) => [c.id, c.title])), (id) => d.words().t("conversationFallback", { id }));

  /** Reads the conversations the backend lists for the share dialog; a backend that lists none leaves the tabs' own. */
  async function readNames(): Promise<string | null> {
    try {
      known = readCandidates(await call("page.conversations"));
      return null;
    } catch (error) {
      // Not listed: the dialog offers the conversations the tabs know, and says why it has no titles.
      const message = messageOf(error);
      return listFailure(message) === "denied" ? d.words().t("shNamesDenied") : d.words().t("shNamesFailed", { reason: message });
    }
  }

  function openShare(t: Tab): Promise<void> {
    return openShareDialog(t, {
      w: d.words(),
      dialogSlot: d.dialogSlot(),
      readKnown: async () => { const problem = await readNames(); return { conversations: known, problem }; },
      tabs: d.tabs,
      nameOf,
      applyTabs: d.applyTabs,
      share: (params) => call("page.share", params),
    });
  }

  /** Gives `conversation`, which reads tab `id`, control of it (the person's upgrade), keeping its share's duration. */
  async function allowControl(id: string, conversation: string): Promise<void> {
    const sh = d.tabs()?.tabs.find((x) => x.id === id)?.shares.find((x) => x.conversation === conversation);
    if (sh === undefined) return;
    await d.act("page.share", { tab: id, conversation, level: "control", duration: sh.duration });
  }

  return { nameOf, readNames, openShare, allowControl };
}
