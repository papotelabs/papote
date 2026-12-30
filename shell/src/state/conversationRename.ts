// Renaming a conversation from its menus (`conversation.rename`): the title as the server takes it
// (trimmed, one line, 1 to 60 characters) and what a refusal says. Pure, so it is tested without a page.

import type { Conversation } from "@bindings/Conversation";
import { RpcFailure, codes } from "../api/rpc";

/** The longest title the server takes, in characters; the field stops there. */
export const TITLE_MAX = 60;

/** Said when a rename is refused because a turn runs or waits on a card (`-32002`). */
export const RENAME_WAIT = "Wait for the turn to finish, then rename.";

/** Why Rename… cannot be chosen now, `null` when it can: not while a turn runs or a card waits. */
export function renameWhy(state: Conversation["state"]): string | null {
  return state === "working" || state === "needs-you" || state === "interrupted" ? "wait for the turn to finish" : null;
}

/** The title as the server takes it, trimmed; `null` when nothing is left. */
export function cleanTitle(text: string): string | null {
  const title = text.trim();
  return title === "" ? null : title;
}

/** Why a title is refused before any call, `null` when it can be sent. */
export function titleProblem(text: string): string | null {
  const title = cleanTitle(text);
  if (title === null) return "Type a title.";
  if (title.length > TITLE_MAX) return `A title is at most ${TITLE_MAX} characters.`;
  if (/[\r\n]/.test(title)) return "A title is one line.";
  return null;
}

/** What a failed `conversation.rename` says: the server's words for a refused title, else `explain`. */
export function renameFailure(error: unknown, explain: (error: unknown) => string): string {
  if (error instanceof RpcFailure) {
    if (error.code === codes.conflict) return RENAME_WAIT;
    if (error.code === codes.invalidParams) {
      return `This title is refused: ${error.message}. Use one line of 1 to ${TITLE_MAX} characters, without quotes or a final full stop.`;
    }
  }
  return explain(error);
}

export type RenameOutcome = { kind: "done" } | { kind: "invalid"; error: string } | { kind: "failed"; error: string };

/** Renames `id` to the trimmed `text`; a title that cannot be sent is said before any call. */
export async function submitConversationRename(
  id: string,
  text: string,
  rename: (id: string, title: string) => Promise<void>,
  explain: (error: unknown) => string,
): Promise<RenameOutcome> {
  const problem = titleProblem(text);
  if (problem !== null) return { kind: "invalid", error: problem };
  try {
    await rename(id, text.trim());
    return { kind: "done" };
  } catch (error) {
    return { kind: "failed", error: renameFailure(error, explain) };
  }
}
