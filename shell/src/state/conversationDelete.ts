// Delete… of the conversation menus: no dialog. The conversation leaves the lists at once (its
// header patched to `null`), the open one closes, and a toast "Conversation deleted" offers Undo
// for the backend's `undoMs` (wiki: App shell and workspace, The panel; Conversations and agents,
// Deleting). Undo calls `conversation.restore`; its failure is said in a toast. Several selected
// rows (the bulk row menu) are deleted after a dialog, with one toast whose Undo restores them all.

import { RpcFailure, codes } from "../api/rpc";
import { deleteConversation, messageOf, restoreConversation } from "./client";
import { conversationParam, navigate, withConversation } from "./router";
import { toasts } from "./toasts";
import { bt, btCount } from "./bulkStrings";
import { runEach, type BulkResult } from "./conversationBulk";

/** What signs the shell's own toasts, said to a screen reader and on hover. */
const FROM = "Papote";
const owner = {};

function restoreFailed(error: unknown): string {
  return error instanceof RpcFailure && error.code === codes.conflict
    ? "The conversation can no longer be restored: the time to undo has passed."
    : `The conversation could not be restored: ${messageOf(error)}`;
}

/** Deletes it; throws the backend's refusal (a running turn) for the menu to show. */
export async function deleteWithUndo(id: string): Promise<void> {
  const undoMs = await deleteConversation(id);
  if (conversationParam() === id) navigate(withConversation(null));
  toasts.pushView(
    owner,
    `delete:${id}`,
    FROM,
    { text: "Conversation deleted", action: { label: "Undo" }, timeoutMs: undoMs },
    () => {
      restoreConversation(id).catch((error: unknown) => {
        toasts.pushView(owner, `restore:${id}`, FROM, { text: restoreFailed(error), tone: "danger" }, null);
      });
    },
    { fixed: true },
  );
}

/**
 * Deletes each of `ids` at once (the bulk row menu, after its dialog). Those deleted leave as one
 * does; one toast says how many and its Undo restores them all, for the shortest undo window of
 * them. A failure stops none of the others: the caller says the failures.
 */
export async function deleteManyWithUndo(ids: readonly string[]): Promise<BulkResult<number>> {
  const result = await runEach(ids, deleteConversation);
  const gone = result.done.map((d) => d.id);
  if (gone.length === 0) return result;
  const open = conversationParam();
  if (open !== null && gone.includes(open)) navigate(withConversation(null));
  const undoMs = Math.min(...result.done.map((d) => d.value));
  toasts.pushView(
    owner,
    `delete:${gone.join(",")}`,
    FROM,
    { text: btCount("toast.deleted", gone.length), action: { label: "Undo" }, timeoutMs: undoMs },
    () => {
      void runEach(gone, restoreConversation).then((restored) => {
        const first = restored.failed[0];
        if (first === undefined) return;
        const text = bt("toast.restoreFailed", { failed: restored.failed.length, count: gone.length, message: messageOf(first.error) });
        toasts.pushView(owner, `restore:${gone.join(",")}`, FROM, { text, tone: "danger" }, null);
      });
    },
    { fixed: true },
  );
  return result;
}
