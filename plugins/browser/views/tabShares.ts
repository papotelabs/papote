// The conversations the Browser tab (tab.ts) shares the person's tabs with: their titles, as
// `page.conversations` last listed them, the share dialog (tabParts.ts) and the person's upgrade of
// a reading share to control. tab.ts draws the window; this keeps what it knows of the conversations.
//
// The titles are read again when a tab list names a conversation they lack (`want`): a conversation
// started after the last read. A read that failed is tried again after a wait that doubles (2 s to a
// minute), never on each poll of the list; a conversation a good read did not list (another
// workspace's, one that ended) is not read for again, until another one comes.

import { call } from "@papote/plugin/view";
import { messageOf } from "./model.ts";
import type { slot } from "./slot.ts";
import type { Words } from "./strings.ts";
import { openShareDialog } from "./tabParts.ts";
import { distinctTitles, listFailure, namedConversations, readCandidates, shortId, type Candidate, type Tab, type Tabs } from "./tabsModel.ts";

/** The first wait after a failed read of the titles, and the longest. */
export const NAMES_RETRY_MS = 2000;
export const NAMES_RETRY_MAX_MS = 60_000;

/** What the sharing needs from the window; getters, as the words and the slot change after it is made. */
export interface SharesDeps {
  words(): Words;
  tabs(): Tabs | null;
  /** The tab the window shows now, if any. */
  shownId(): string | null;
  /** Reads the tab list again until a fresh one is applied (tab.ts `freshList`): `false` when none could be. */
  freshList(): Promise<boolean>;
  dialogSlot(): ReturnType<typeof slot>;
  applyTabs(answer: unknown, what: string): void;
  /** A call that answers the tab list (tab.ts `act`). */
  act(handler: string, args: Record<string, unknown>): Promise<void>;
  /** The titles changed: the window draws again. */
  changed(): void;
  /** The clock; `Date.now` by default. */
  now?(): number;
}

export function tabShares(d: SharesDeps) {
  /** The conversations as `page.conversations` last listed them, and their titles told apart. */
  let known: Candidate[] = [];
  let titles = new Map<string, string>();
  /** Conversations a good read did not list: a tab list naming only these reads nothing. */
  const unlisted = new Set<string>();
  let reading: Promise<string | null> | null = null;
  let failures = 0;
  let retryAt = 0;
  const now = () => (d.now ? d.now() : Date.now());

  /** A conversation's name: its title; Untitled for an empty one; "Conversation …id" while unknown. */
  const nameOf = (conversation: string): string => {
    const title = titles.get(conversation);
    const id = shortId(conversation);
    if (title === undefined) return d.words().t("conversationUnknown", { id });
    return title === "" ? d.words().t("conversationFallback", { id }) : title;
  };

  /** Reads the conversations the backend lists; answers why it could not, in words, or `null`. */
  function readNames(): Promise<string | null> {
    reading ??= (async () => {
      try {
        known = readCandidates(await call("page.conversations"));
        titles = distinctTitles(known, (title, id) => d.words().t("conversationSame", { title, id }));
        failures = 0;
        d.changed();
        return null;
      } catch (error) {
        failures += 1;
        retryAt = now() + Math.min(NAMES_RETRY_MAX_MS, NAMES_RETRY_MS * 2 ** (failures - 1));
        // Not listed: the dialog offers the conversations the tabs know, and says why it has no titles.
        const message = messageOf(error);
        return listFailure(message) === "denied" ? d.words().t("shNamesDenied") : d.words().t("shNamesFailed", { reason: message });
      } finally {
        reading = null;
      }
    })();
    return reading;
  }

  /** A fresh tab list: reads the titles again when it names a conversation they lack, unless that would hammer the backend. */
  function want(tabs: readonly Tab[]): void {
    const missing = namedConversations(tabs).filter((id) => !titles.has(id));
    if (missing.length === 0 || reading !== null) return;
    if (failures > 0 ? now() < retryAt : missing.every((id) => unlisted.has(id))) return;
    void readNames().then((problem) => {
      if (problem === null) for (const id of missing) if (!titles.has(id)) unlisted.add(id);
    });
  }

  function openShare(t: Tab): Promise<void> {
    return openShareDialog(t, {
      w: d.words(),
      dialogSlot: d.dialogSlot(),
      readKnown: async () => { const problem = await readNames(); return { conversations: known, problem }; },
      tabs: d.tabs,
      shown: d.shownId() === t.id,
      current: async (id) => ((await d.freshList()) ? { fresh: true, tab: d.tabs()?.tabs.find((x) => x.id === id) } : { fresh: false }),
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

  return { nameOf, want, openShare, allowControl };
}
