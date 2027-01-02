// Secret conversations, as the shell knows them (wiki: Secret conversations): one that lives in the
// backend's memory only. The shell keeps nothing of it either: no draft, no order, no remembered
// place and no Recent entry of it reaches localStorage or sessionStorage, and the search and the
// Activity never list it. This leaf answers "is this id a secret one?" for the stores that persist
// things by conversation id; it imports nothing of the shell, so each of them may ask.

import type { Conversation } from "@bindings/Conversation";

/** Ids the shell created or opened as secret: known before the list's snapshot says so. */
const marked = new Set<string>();

/** Reads the conversation's header from the lists held (state/client.ts registers it). */
let lookup: (id: string) => boolean | undefined = () => false;

/** Registers how the lists say a conversation is secret (undefined: no list holds its header yet). */
export function setSecretLookup(fn: (id: string) => boolean | undefined): void {
  lookup = fn;
}

/** Whether a conversation header is a secret conversation's. */
export function isSecret(conversation: (Pick<Conversation, "secret"> & { id?: string }) | null | undefined): boolean {
  if (conversation?.secret !== true) return false;
  // A header seen as secret keeps its id excluded after the header disappears.
  if (typeof conversation.id === "string") marked.add(conversation.id);
  return true;
}

/** Notes that `id` is secret, at once: its creation answered before any list did. */
export function markSecret(id: string): void {
  marked.add(id);
}

/** Whether `id` is a secret conversation, as far as this window knows. */
export function isSecretId(id: string): boolean {
  if (marked.has(id)) return true;
  if (lookup(id) !== true) return false;
  // Seen secret once (a list from another window): stays secret after its header disappears.
  marked.add(id);
  return true;
}

/** Whether `id` is known secret (true) or known not (false); undefined while no list holds its header. */
export function secretStatus(id: string): boolean | undefined {
  return isSecretId(id) ? true : lookup(id);
}

/** The conversation an address opens: its `?c=` or its `/c/<id>` entry form; null when none. */
export function conversationOfAddress(address: string): string | null {
  const url = new URL(address, "https://papote.invalid");
  const open = url.searchParams.get("c");
  if (open !== null) return open;
  const entry = /^\/c\/([^/]+)\/?$/.exec(url.pathname);
  if (!entry?.[1]) return null;
  try {
    return decodeURIComponent(entry[1]);
  } catch {
    return entry[1];
  }
}

/** `rows` without the secret conversations. */
export function withoutSecret<T extends Pick<Conversation, "secret"> & { id?: string }>(rows: readonly T[]): T[] {
  return rows.filter((c) => !isSecret(c));
}

/**
 * `address` (path, query and fragment) as it may be remembered: when it opens a secret conversation
 * (`?c=<id>` or `/c/<id>`), that conversation and the fragment naming one of its messages are left
 * out. With `untilKnown`, so is one whose header no list holds yet: its secret status is unknown.
 */
export function addressWithoutSecret(address: string, untilKnown = false): string {
  const url = new URL(address, "https://papote.invalid");
  const open = conversationOfAddress(address);
  if (open === null) return address;
  if (!isSecretId(open) && !(untilKnown && lookup(open) === undefined)) return address;
  // The entry form `/c/<id>[#message]` names nothing else worth keeping.
  if (url.searchParams.get("c") === null) return "/";
  url.searchParams.delete("c");
  return `${url.pathname}${url.search}`;
}
