// Delete conversation of the conversation menus, and Reject of a prepared conversation's review: no dialog. The conversation leaves the lists at once (its
// header patched to `null`), the open one closes, and a toast naming it ("“Weekly report” deleted") offers Undo
// for the backend's `undoMs` (wiki: App shell and workspace, The panel; Conversations and agents,
// Deleting). Undo calls `conversation.restore`; its failure is said in a toast. Several selected
// rows (the bulk row menu) are deleted after a dialog, with one toast whose Undo restores them all.
// A deleted conversation's draft (its text and images) stays until the undo window is over, so a
// restored one comes back as it was left; it is forgotten then, or at once when a restore fails.

import { RpcFailure, codes } from "../api/rpc";
import { draftFiles, draftImages } from "./attach";
import { deleteConversation, knownConversation, messageOf, rejectConversation, restoreConversation, topics } from "./client";
import { closeSecret, wipeSecret, wiped } from "./secretClose";
import { isSecretId } from "./secretConversation";
import { dropDraft } from "./drafts";
import { conversationParam, navigate, withConversation } from "./router";
import { toasts } from "./toasts";
import { bt, btCount } from "./bulkStrings";
import { cvt, namedToast } from "./conversationStrings";
import { runEach, type BulkResult } from "./conversationBulk";

/** What signs the shell's own toasts, said to a screen reader and on hover. */
const FROM = cvt("toast.from");
const owner = {};

function restoreFailed(error: unknown): string {
  return error instanceof RpcFailure && error.code === codes.conflict
    ? cvt("restore.expired")
    : cvt("restore.failed", { message: messageOf(error) });
}

/** The timer that forgets each deleted conversation's draft when its undo window ends. */
const forgetting = new Map<string, ReturnType<typeof setTimeout>>();

/** Forgets the draft of a conversation that is gone for good, in memory and in storage. */
function forgetDraft(id: string): void {
  const timer = forgetting.get(id);
  if (timer !== undefined) clearTimeout(timer);
  forgetting.delete(id);
  dropDraft(id);
  draftImages.drop(id);
  draftFiles.drop(id);
}

/** Forgets the drafts of `ids` once `undoMs` have passed, unless an Undo keeps them first. */
function forgetLater(ids: readonly string[], undoMs: number): void {
  for (const id of ids) {
    const old = forgetting.get(id);
    if (old !== undefined) clearTimeout(old);
    forgetting.set(id, setTimeout(() => { forgetDraft(id); }, undoMs));
  }
}

/** Undo was pressed: the drafts of `ids` stay while they are restored. */
function keepDrafts(ids: readonly string[]): void {
  for (const id of ids) {
    const timer = forgetting.get(id);
    if (timer !== undefined) clearTimeout(timer);
    forgetting.delete(id);
  }
}

/** A view still on a restored conversation shows "not found" (its topic failed after the delete): subscribes it again. */
function reopen(ids: readonly string[]): void {
  topics.refresh((topic) => ids.some((id) => topic === `conversation/${id}`));
}

/** Deletes it; throws the backend's refusal (a running turn) for the menu to show. Its toast names it by `title`. */
export async function deleteWithUndo(id: string, title = ""): Promise<void> {
  // A secret conversation is wiped for good: asked first when it holds something, and no Undo (secretClose.ts).
  if (isSecretId(id)) {
    await closeSecret(id, title);
    return;
  }
  await removeWithUndo(id, deleteConversation, namedToast(title, "delete.done", "delete.doneUntitled"));
}

/**
 * Rejects a conversation an agent prepared (its review's Reject): it leaves as a deleted one does,
 * with the same Undo; its preparer was told, and an Undo does not take that back. Throws the
 * backend's refusal (the task was sent meanwhile) for the review to show.
 */
export async function rejectWithUndo(id: string, reason: string, title = ""): Promise<void> {
  await removeWithUndo(id, (c) => rejectConversation(c, reason), namedToast(title, "review.rejectedNamed", "review.rejectedUntitled"));
}

/** `remove` deletes it and answers its undo window: the conversation closes, and a toast offers Undo. */
async function removeWithUndo(id: string, remove: (id: string) => Promise<number>, text: string): Promise<void> {
  const undoMs = await remove(id);
  forgetLater([id], undoMs);
  if (conversationParam() === id) navigate(withConversation(null));
  toasts.pushView(
    owner,
    `delete:${id}`,
    FROM,
    { text, action: { label: cvt("delete.undo") }, timeoutMs: undoMs },
    () => {
      keepDrafts([id]);
      restoreConversation(id).then(() => { reopen([id]); }).catch((error: unknown) => {
        forgetDraft(id);
        toasts.pushView(owner, `restore:${id}`, FROM, { text: restoreFailed(error), tone: "danger", cause: messageOf(error) }, null);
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
export async function deleteManyWithUndo(selected: readonly string[]): Promise<BulkResult<number>> {
  // Secret ones are closed and wiped one by one, each asked when it holds something; none has an Undo.
  const ids = selected.filter((id) => !isSecretId(id));
  const failed: BulkResult<number>["failed"] = [];
  const wipedIds: string[] = [];
  for (const id of selected.filter((s) => isSecretId(s))) {
    try {
      if (await wipeSecret(id, knownConversation(id)?.title ?? "")) wipedIds.push(id);
    } catch (error) {
      failed.push({ id, error });
    }
  }
  wiped(wipedIds);
  const result = await runEach(ids, deleteConversation);
  result.failed.push(...failed);
  const gone = result.done.map((d) => d.id);
  // The wiped ones are done too (the caller restores focus from `done`), but have no Undo: added after the toast's window is set.
  const secretDone = wipedIds.map((id) => ({ id, value: 0 }));
  if (gone.length === 0) {
    result.done.push(...secretDone);
    return result;
  }
  const open = conversationParam();
  if (open !== null && gone.includes(open)) navigate(withConversation(null));
  const undoMs = Math.min(...result.done.map((d) => d.value));
  forgetLater(gone, undoMs);
  toasts.pushView(
    owner,
    `delete:${gone.join(",")}`,
    FROM,
    { text: btCount("toast.deleted", gone.length), action: { label: cvt("delete.undo") }, timeoutMs: undoMs },
    () => {
      keepDrafts(gone);
      void runEach(gone, restoreConversation).then((restored) => {
        reopen(restored.done.map((d) => d.id));
        for (const f of restored.failed) forgetDraft(f.id);
        const first = restored.failed[0];
        if (first === undefined) return;
        const text = bt("toast.restoreFailed", { failed: restored.failed.length, count: gone.length, message: messageOf(first.error) });
        toasts.pushView(owner, `restore:${gone.join(",")}`, FROM, { text, tone: "danger", cause: messageOf(first.error) }, null);
      });
    },
    { fixed: true },
  );
  result.done.push(...secretDone);
  return result;
}
