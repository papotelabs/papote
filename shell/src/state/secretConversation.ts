// Secret conversations, as the shell knows them (wiki: Secret conversations): one that lives in the
// backend's memory only. The shell keeps nothing of it either: no draft, no order, no remembered
// place and no Recent entry of it reaches localStorage or sessionStorage, and the search and the
// Activity never list it. This leaf answers "is this id a secret one?" for the stores that persist
// things by conversation id; it imports nothing of the shell, so each of them may ask.

import type { Conversation } from "@bindings/Conversation";

/** Ids the shell created or opened as secret: known before the list's snapshot says so. */
const marked = new Set<string>();

/** Reads the conversation's header from the lists held (state/client.ts registers it). */
let lookup: (id: string) => boolean = () => false;

/** Registers how the lists say a conversation is secret. */
export function setSecretLookup(fn: (id: string) => boolean): void {
  lookup = fn;
}

/** Whether a conversation header is a secret conversation's. */
export function isSecret(conversation: Pick<Conversation, "secret"> | null | undefined): boolean {
  return conversation?.secret === true;
}

/** Notes that `id` is secret, at once: its creation answered before any list did. */
export function markSecret(id: string): void {
  marked.add(id);
}

/** Whether `id` is a secret conversation, as far as this window knows. */
export function isSecretId(id: string): boolean {
  return marked.has(id) || lookup(id);
}

/** `rows` without the secret conversations. */
export function withoutSecret<T extends Pick<Conversation, "secret">>(rows: readonly T[]): T[] {
  return rows.filter((c) => !isSecret(c));
}

/**
 * `address` (path, query and fragment) as it may be remembered: when it opens a secret conversation
 * (`?c=<id>`), that conversation and the fragment naming one of its messages are left out.
 */
export function addressWithoutSecret(address: string): string {
  const url = new URL(address, "http://papote.invalid");
  const open = url.searchParams.get("c");
  if (open === null || !isSecretId(open)) return address;
  url.searchParams.delete("c");
  return `${url.pathname}${url.search}`;
}
