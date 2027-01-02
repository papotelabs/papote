// What the person has typed in each conversation's composer and not sent yet, kept while the
// panel shows another conversation and across a reload: each draft is also written to
// localStorage under `papote.draft.<conversation id>`, read back the first time it is asked for.
// A refused or full storage leaves the draft in memory only. Once a session, the drafts of
// conversations no longer listed (deleted in another window, purged) are forgotten (pruneDrafts).
// A remote backend's drafts have keys of their own (state/serverStorage.ts): each server's list
// prunes its own drafts only.

import { createStore } from "solid-js/store";
import { browserStorage, readStored, storedIds, writeStored } from "./browserStorage";
import { isSecretId } from "./secretConversation";
import { serverKeyPrefix } from "./serverStorage";

const WRITE_DELAY_MS = 300;

/** The keys' prefix for the server the shell talks to: `papote.draft.` for this machine's own. */
const keyPrefix = (): string => serverKeyPrefix("draft");
const key = (conversation: string): string => keyPrefix() + conversation;

const [drafts, setDrafts] = createStore<Record<string, string>>({});
const pending = new Map<string, ReturnType<typeof setTimeout>>();

function writeNow(conversation: string): void {
  const timer = pending.get(conversation);
  if (timer !== undefined) clearTimeout(timer);
  pending.delete(conversation);
  // A secret conversation's draft stays in memory: nothing of it reaches storage.
  if (isSecretId(conversation)) return;
  const text = drafts[conversation] ?? "";
  writeStored(key(conversation), text === "" ? null : text);
}

/** Writes every draft still waiting for its debounce, as the page goes away. */
export function flushDrafts(): void {
  for (const conversation of pending.keys()) writeNow(conversation);
}

if (typeof window !== "undefined") window.addEventListener("pagehide", flushDrafts);

export function draftOf(conversation: string): string {
  if (!(conversation in drafts)) {
    // First ask: take what a previous run stored. Writing a store key here, from inside a
    // tracking scope, does not re-run the reader: the value is returned directly below.
    const stored = readStored(key(conversation)) ?? "";
    setDrafts(conversation, stored);
    return stored;
  }
  const text = drafts[conversation];
  // Only text: an id such as `constructor` would otherwise read Object's own function.
  return typeof text === "string" ? text : "";
}

/**
 * The draft once `sent` has gone: what was typed after it while it was being sent, or the draft
 * whole when it was edited elsewhere meanwhile (nothing typed is lost).
 */
export function draftAfterSend(now: string, sent: string): string {
  return now.startsWith(sent) ? now.slice(sent.length).trimStart() : now;
}

/** Sets the draft; an empty text (the message was sent) drops the stored key at once. */
export function setDraft(conversation: string, text: string): void {
  setDrafts(conversation, text);
  if (text === "") {
    writeNow(conversation);
    return;
  }
  const timer = pending.get(conversation);
  if (timer !== undefined) clearTimeout(timer);
  pending.set(conversation, setTimeout(() => { writeNow(conversation); }, WRITE_DELAY_MS));
}

/** Forgets the draft of a conversation that was deleted, in memory and in storage. */
export function dropDraft(conversation: string): void {
  setDrafts(conversation, "");
  writeNow(conversation);
}

/**
 * Forgets every draft, stored or in memory, of a conversation `listed` says is gone: run with
 * the `conversations` snapshot, which lists every conversation there is on this server. Only this
 * server's stored drafts are looked at: another server's are not its list's to judge.
 */
export function pruneDrafts(listed: (conversation: string) => boolean, store: Storage | null = browserStorage()): void {
  for (const conversation of new Set([...storedIds(keyPrefix(), store), ...Object.keys(drafts)])) {
    if (listed(conversation)) continue;
    const timer = pending.get(conversation);
    if (timer !== undefined) clearTimeout(timer);
    pending.delete(conversation);
    setDrafts(conversation, "");
    writeStored(key(conversation), null, store);
  }
}

// Pasted images are not kept: `draftImages.ts` stays in memory, so a reload drops them.
