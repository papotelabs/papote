// Editing a conversation's tags from its menus (`conversation.setTags`, which replaces the whole
// list): the rule the server keeps (lower case, a space as `-`, 1 to 32 characters, at most 12, no
// duplicates), applied as the person types where it is cheap, and what a refusal says. The server's
// answer is the list kept. Pure, so it is tested without a page.

import type { Conversation } from "@bindings/Conversation";
import { RpcFailure, codes } from "../api/rpc";
import { dmt } from "./dockMenuStrings";

/** The most tags a conversation keeps. */
export const TAGS_MAX = 12;
/** The longest tag, in characters. */
export const TAG_MAX_LENGTH = 32;

/** A tag as the server keeps it: trimmed, lower case, each run of spaces one `-`. */
export function normaliseTag(text: string): string {
  return text.trim().toLowerCase().replace(/\s+/g, "-");
}

/** `tags` each normalised, the empty and the repeated left out, cut to {@link TAGS_MAX}. */
export function normaliseTags(tags: readonly string[]): string[] {
  const out: string[] = [];
  for (const raw of tags) {
    const tag = normaliseTag(raw);
    if (tag === "" || out.includes(tag)) continue;
    out.push(tag);
    if (out.length >= TAGS_MAX) break;
  }
  return out;
}

/** `tags` without `tag`: what Remove tag sends. */
export function withoutTag(tags: readonly string[], tag: string): string[] {
  return tags.filter((t) => t !== tag);
}

/**
 * Why its tags cannot be edited now, `null` when they can: not on a hidden automated run (read
 * only), nor while a turn runs or a card waits (the change would show only at the turn's end).
 */
export function tagsWhy(conversation: Pick<Conversation, "state"> & Partial<Pick<Conversation, "automation">>): string | null {
  if (conversation.automation !== undefined) return dmt("tags.why.run");
  return conversation.state === "working" || conversation.state === "needs-you" || conversation.state === "interrupted" ? dmt("tags.why.turn") : null;
}

/** What a failed `conversation.setTags` says: the server's words for a refused list, else `explain`. */
export function tagsFailure(error: unknown, explain: (error: unknown) => string): string {
  if (error instanceof RpcFailure) {
    if (error.code === codes.conflict) return dmt("tags.wait");
    if (error.code === codes.invalidParams) return dmt("tags.refused", { message: error.message });
  }
  return explain(error);
}

export type TagsOutcome = { kind: "done"; tags: string[] } | { kind: "failed"; error: string };

/** Sends `tags` normalised as conversation `id`'s whole list; answers the list the server kept. */
export async function submitConversationTags(
  id: string,
  tags: readonly string[],
  setTags: (id: string, tags: string[]) => Promise<string[]>,
  explain: (error: unknown) => string,
): Promise<TagsOutcome> {
  try {
    return { kind: "done", tags: await setTags(id, normaliseTags(tags)) };
  } catch (error) {
    return { kind: "failed", error: tagsFailure(error, explain) };
  }
}
