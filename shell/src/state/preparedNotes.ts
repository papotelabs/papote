// What a prepared conversation's setup asked for and the workspace lacked (wiki: Prepared
// conversations, step 4): the note above the new conversation's composer, until the person sends
// or dismisses it. Kept like the draft it goes with, in localStorage under
// `papote.prepared-note.<conversation id>`, so a reload keeps both; a refused storage keeps it in
// memory only. And the one-shot request that the composer take the focus once it is drawn.

import type { SetupField } from "@bindings/SetupField";
import { createSignal } from "solid-js";
import { createStore } from "solid-js/store";
import { browserStorage, readStored, storedIds, writeStored } from "./browserStorage";
import type { SetupReplacement } from "./preparedFlow";
import { isSecretId } from "./secretConversation";
import { serverKeyPrefix } from "./serverStorage";

const FIELDS: readonly SetupField[] = ["agent", "provider", "model"];

/** The keys' prefix for the server the shell talks to, as drafts.ts's: `papote.prepared-note.` for this machine's own. */
const keyPrefix = (): string => serverKeyPrefix("prepared-note");
const key = (conversation: string): string => keyPrefix() + conversation;

const [notes, setNotes] = createStore<Record<string, SetupReplacement[] | undefined>>({});

/** The stored note, kept only if it is a list of well-formed replacements. */
function parseNote(text: string | null): SetupReplacement[] {
  if (text === null) return [];
  try {
    const value: unknown = JSON.parse(text);
    if (!Array.isArray(value)) return [];
    return value.flatMap((item: unknown): SetupReplacement[] => {
      if (typeof item !== "object" || item === null) return [];
      const { field, value: wanted } = item as Record<string, unknown>;
      const known = FIELDS.find((f) => f === field);
      return known !== undefined && typeof wanted === "string" ? [{ field: known, value: wanted }] : [];
    });
  } catch {
    return [];
  }
}

/** The conversation's note; empty when there is none. An empty one is not kept in memory. */
export function noteOf(conversation: string): readonly SetupReplacement[] {
  if (!(conversation in notes)) {
    const stored = parseNote(readStored(key(conversation)));
    if (stored.length > 0) setNotes(conversation, stored);
    return stored;
  }
  // The store says `__proto__` is "in" it: only a list is a note.
  const note = notes[conversation];
  return Array.isArray(note) ? note : [];
}

export function setNote(conversation: string, replaced: readonly SetupReplacement[]): void {
  const copy = replaced.map((r) => ({ ...r }));
  setNotes(conversation, copy.length === 0 ? undefined : copy);
  // A secret conversation's note stays in memory: nothing of it reaches storage.
  if (isSecretId(conversation)) return;
  writeStored(key(conversation), copy.length === 0 ? null : JSON.stringify(copy));
}

/** Drops the note: dismissed, or the first message sent (a deleted conversation's goes with pruneNotes). */
export function dropNote(conversation: string): void {
  setNote(conversation, []);
}

/**
 * Forgets every note, stored or in memory, of a conversation `listed` says is gone: run with
 * the `conversations` snapshot, which lists every conversation there is on this server, as
 * drafts.ts's pruneDrafts: another server's stored notes are left alone.
 */
export function pruneNotes(listed: (conversation: string) => boolean, store: Storage | null = browserStorage()): void {
  for (const conversation of new Set([...storedIds(keyPrefix(), store), ...Object.keys(notes)])) {
    if (listed(conversation)) continue;
    setNotes(conversation, undefined);
    writeStored(key(conversation), null, store);
  }
}

const [focusFor, setFocusFor] = createSignal<string | null>(null);

/** Asks the composer of `conversation` for the focus, cursor at the end, once it is drawn. */
export function requestComposerFocus(conversation: string): void {
  setFocusFor(conversation);
}

/** True once for the conversation whose composer was asked for the focus; read in a tracking scope. */
export function takeComposerFocus(conversation: string): boolean {
  if (focusFor() !== conversation) return false;
  setFocusFor(null);
  return true;
}
