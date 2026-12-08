// What a prepared conversation's setup asked for and the workspace lacked (wiki: Prepared
// conversations, step 4): the note above the new conversation's composer, until the person sends
// or dismisses it. Kept like the draft it goes with, in localStorage under
// `papote.prepared-note.<conversation id>`, so a reload keeps both; a refused storage keeps it in
// memory only. And the one-shot request that the composer take the focus once it is drawn.

import type { SetupField } from "@bindings/SetupField";
import { createSignal } from "solid-js";
import { createStore } from "solid-js/store";
import { browserStorage, readStored, writeStored } from "./browserStorage";
import type { SetupReplacement } from "./preparedFlow";

const KEY_PREFIX = "papote.prepared-note.";
const FIELDS: readonly SetupField[] = ["agent", "provider", "model"];

const key = (conversation: string): string => KEY_PREFIX + conversation;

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
  writeStored(key(conversation), copy.length === 0 ? null : JSON.stringify(copy));
}

/** Drops the note: dismissed, or the first message sent (a deleted conversation's goes with pruneNotes). */
export function dropNote(conversation: string): void {
  setNote(conversation, []);
}

/**
 * Forgets every note, stored or in memory, of a conversation `listed` says is gone: run with
 * the `conversations` snapshot, which lists every conversation there is, as drafts.ts's pruneDrafts.
 */
export function pruneNotes(listed: (conversation: string) => boolean, store: Storage | null = browserStorage()): void {
  const stored: string[] = [];
  try {
    for (let i = 0; store !== null && i < store.length; i += 1) {
      const k = store.key(i);
      if (k?.startsWith(KEY_PREFIX)) stored.push(k.slice(KEY_PREFIX.length));
    }
  } catch {
    // A storage that refuses to be read holds nothing to prune.
  }
  for (const conversation of new Set([...stored, ...Object.keys(notes)])) {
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
