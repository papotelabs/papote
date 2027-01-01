// Closing a secret conversation (wiki: Secret conversations). The backend drops it, and the secret
// conversations started from it, from memory for good at `conversation.delete`: there is no undo
// window, so no toast offers Undo. The person is asked first only when it holds something: the
// dialog (ui/dock/SecretCloseDialog.tsx) says the content and its child conversations are wiped.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import { createSignal } from "solid-js";
import { markedOf } from "../ui/dock/markedMessage";
import { draftFiles, draftImages } from "./attach";
import { deleteConversation, knownConversation, topics } from "./client";
import { dropDraft } from "./drafts";
import { conversationParam, navigate, withConversation } from "./router";

/** What the dialog asks about: the conversation, its name and how many conversations go with it. */
export interface WipeRequest {
  id: string;
  title: string;
  children: number;
}

const [request, setRequest] = createSignal<WipeRequest | null>(null);
/** The close waiting for the person's answer; null when none. */
export const wipeRequest = request;

let answer: ((wipe: boolean) => void) | null = null;

/** The person's answer to the open dialog: true closes and wipes, false keeps it open. */
export function answerWipe(wipe: boolean): void {
  const settle = answer;
  answer = null;
  setRequest(null);
  settle?.(wipe);
}

/** Asks; a request still open is answered "keep" first. */
function askWipe(r: WipeRequest): Promise<boolean> {
  answerWipe(false);
  return new Promise((resolve) => {
    answer = resolve;
    setRequest(r);
  });
}

/** The secret conversations started from `id`, directly or through those it started (`preparedBy` links). */
export function childrenOf(id: string): Conversation[] {
  const all = Object.values((topics.peek("conversations") as ConversationsSnapshot | undefined)?.conversations ?? {});
  const found: Conversation[] = [];
  const frontier = [id];
  for (let parent = frontier.pop(); parent !== undefined; parent = frontier.pop()) {
    for (const c of all) {
      if (c?.preparedBy?.conversation === parent && c.id !== id && !found.some((f) => f.id === c.id)) {
        found.push(c);
        frontier.push(c.id);
      }
    }
  }
  return found;
}

/**
 * Whether the conversation holds anything worth a question: a message beyond Papote's start
 * notice. Read from its snapshot when open, else from its header's count (a top-level secret
 * conversation always holds the notice; a child may not); unknown counts as holding something.
 */
export function holdsContent(id: string): boolean {
  const snapshot = topics.peek(`conversation/${id}`) as ConversationSnapshot | undefined;
  if (snapshot !== undefined) return Object.values(snapshot.messages).some((m) => markedOf(m)?.kind !== "secret");
  const c = knownConversation(id);
  if (c === undefined) return true;
  return c.messageCount > (c.preparedBy === undefined ? 1 : 0);
}

/**
 * Closes the secret conversation `id`, named `title`: asks first when it holds something, then
 * wipes it. Answers false when the person kept it open. Throws the backend's refusal (a running
 * turn) for the menu to show.
 */
export async function closeSecret(id: string, title: string): Promise<boolean> {
  if (!(await confirmWipe(id, title))) return false;
  await deleteConversation(id);
  forgetSecret(id);
  return true;
}

/** Asks whether to wipe `id` when it holds something (any way of closing or ending it); true when nothing is asked or the person agrees. */
export async function confirmWipe(id: string, title: string): Promise<boolean> {
  return !holdsContent(id) || askWipe({ id, title, children: childrenOf(id).length });
}

/** The shell's own traces of a secret conversation the backend dropped: its draft, and the open view. */
export function forgetSecret(id: string): void {
  dropDraft(id);
  draftImages.drop(id);
  draftFiles.drop(id);
  if (conversationParam() === id) navigate(withConversation(null));
}
