// Mark done, Reopen and End conversation as the menus, the composer and the bulk row menu run them.
// A plain End (not a working folder's end action: conversationEnd.ts, which has no way back) is
// followed by a toast naming the conversation, or how many, whose Undo puts each back in the state
// it was in (your turn or done); an Undo that fails is said in a danger toast. As Delete's
// (conversationDelete.ts), with no window of the backend's: the toast's own time.

import type { Conversation } from "@bindings/Conversation";
import { messageOf, setConversationState } from "./client";
import { runEach, type BulkResult } from "./conversationBulk";
import { cvt, namedToast } from "./conversationStrings";
import { bt, btCount } from "./bulkStrings";
import { confirmWipe, forgetSecrets, wiped as wipedToast } from "./secretClose";
import { isSecretId } from "./secretConversation";
import { toasts } from "./toasts";

/** What a state change reads of a conversation: its id, its title for the toast, the state to go back to. */
export type StateTarget = Pick<Conversation, "id" | "title" | "state">;
type To = "done" | "ended" | "your-turn";

const owner = {};

/** The state an Undo puts an ended conversation back in: done stays done, any other is the person's turn. */
function before(state: Conversation["state"]): "done" | "your-turn" {
  return state === "done" ? "done" : "your-turn";
}

/**
 * Sets one conversation's state; an End offers Undo. Answers "cancelled" when the person kept a
 * secret conversation open instead of wiping it (nothing changed: the caller stays where it is),
 * else "applied". Throws the backend's refusal for the caller to show.
 */
export async function setStateWithUndo(c: StateTarget, to: To): Promise<"applied" | "cancelled"> {
  // The backend drops a secret conversation at End: asked first when it holds something, and no Undo.
  if (to === "ended" && isSecretId(c.id)) {
    const family = await confirmWipe(c.id, c.title);
    if (family === null) return "cancelled";
    await setConversationState(c.id, to);
    wiped([c.id], family);
    return "applied";
  }
  const back = before(c.state);
  await setConversationState(c.id, to);
  if (to === "ended") offerUndo([{ id: c.id, back }], namedToast(c.title, "end.done", "end.doneUntitled"));
  return "applied";
}

/**
 * Sets the state of each of `rows` at once (the bulk row menu); one failing stops none of the
 * others, and the caller says the failures. Those an End ended get one toast with Undo.
 */
export async function setStatesWithUndo(all: readonly StateTarget[], to: To): Promise<BulkResult<void>> {
  // Secret ones are wiped at End: each asked in turn when it holds something, one toast, no Undo.
  const secret = to === "ended" ? all.filter((c) => isSecretId(c.id)) : [];
  const rows = all.filter((c) => !secret.includes(c));
  const gone: string[] = [];
  const family: string[] = [];
  const failedSecret: BulkResult<void>["failed"] = [];
  for (const c of secret) {
    try {
      const ids = await confirmWipe(c.id, c.title);
      if (ids === null) continue;
      await setConversationState(c.id, to);
      gone.push(c.id);
      family.push(...ids);
    } catch (error) {
      failedSecret.push({ id: c.id, error });
    }
  }
  wiped(gone, family);
  const backs = new Map(rows.map((c) => [c.id, before(c.state)]));
  const result = await runEach(rows.map((c) => c.id), (id) => setConversationState(id, to));
  const ended = to === "ended" ? result.done.map((d) => ({ id: d.id, back: backs.get(d.id) ?? "your-turn" })) : [];
  result.failed.push(...failedSecret);
  result.done.push(...gone.map((id) => ({ id, value: undefined })));
  if (ended.length === 0) return result;
  const only = ended.length === 1 ? rows.find((c) => c.id === ended[0]?.id) : undefined;
  const text = only ? namedToast(only.title, "end.done", "end.doneUntitled") : btCount("toast.ended", ended.length);
  offerUndo(ended, text);
  return result;
}

/** Ended secret conversations are gone for good: the shell forgets them and those started from them (`family`), and one toast says so, with no title and no Undo. */
function wiped(ids: readonly string[], family: readonly string[]): void {
  forgetSecrets(family);
  wipedToast(ids);
}

function offerUndo(ended: readonly { id: string; back: "done" | "your-turn" }[], text: string): void {
  const key = ended.map((e) => e.id).join(",");
  toasts.pushView(owner, `end:${key}`, cvt("toast.from"), { text, action: { label: cvt("delete.undo") } }, () => {
    void runEach(ended.map((e) => e.id), (id) => setConversationState(id, ended.find((e) => e.id === id)?.back ?? "your-turn")).then((r) => {
      const first = r.failed[0];
      if (first === undefined) return;
      const message = messageOf(first.error);
      const said = ended.length === 1 ? cvt("end.undoFailed", { message }) : bt("toast.reopenFailed", { failed: r.failed.length, count: ended.length, message });
      toasts.pushView(owner, `reopen:${key}`, cvt("toast.from"), { text: said, tone: "danger", cause: message }, null);
    });
  });
}
