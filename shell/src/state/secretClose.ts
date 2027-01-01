// Closing a secret conversation (wiki: Secret conversations). The backend drops it, and the secret
// conversations started from it, from memory for good at `conversation.delete`: there is no undo
// window, so no toast offers Undo. The person is asked first only when it holds something: the
// dialog (ui/dock/SecretCloseDialog.tsx) says the content and its child conversations are wiped.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createSignal } from "solid-js";
import { markedOf } from "../ui/dock/markedMessage";
import { draftFiles, draftImages } from "./attach";
import { deleteConversation, knownConversation, topics, workspaces } from "./client";
import { cvt } from "./conversationStrings";
import { draftOf, dropDraft } from "./drafts";
import { conversationParam, navigate, withConversation } from "./router";
import { scvCount } from "./secretConvStrings";
import { toasts } from "./toasts";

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
  // Home's list is not held on a workspace route: the workspaces' own lists are read too.
  const lists = [
    (topics.peek("conversations") as ConversationsSnapshot | undefined)?.conversations,
    ...workspaces.list.map((w) => (topics.peek(`workspace/${w.slug}`) as WorkspaceSnapshot | undefined)?.conversations),
  ];
  const seen = new Set<string>();
  const all = lists.flatMap((l) => Object.values(l ?? {})).filter((c): c is Conversation => {
    if (c === null || seen.has(c.id)) return false;
    seen.add(c.id);
    return true;
  });
  const found: Conversation[] = [];
  const frontier = [id];
  for (let parent = frontier.pop(); parent !== undefined; parent = frontier.pop()) {
    for (const c of all) {
      if (c.preparedBy?.conversation === parent && c.id !== id && !found.some((f) => f.id === c.id)) {
        found.push(c);
        frontier.push(c.id);
      }
    }
  }
  return found;
}

/**
 * Whether the conversation holds anything worth a question: a message beyond Papote's start
 * notice, or an unsent draft or attachment. Read from its snapshot when open, else from its
 * header's count (a top-level secret conversation always holds the notice; a child may not);
 * unknown counts as holding something.
 */
export function holdsContent(id: string): boolean {
  if (draftOf(id).trim() !== "" || draftImages.imagesOf(id).length > 0 || draftFiles.filesOf(id).length > 0) return true;
  const snapshot = topics.peek(`conversation/${id}`) as ConversationSnapshot | undefined;
  if (snapshot !== undefined) return Object.values(snapshot.messages).some((m) => markedOf(m)?.kind !== "secret");
  const c = knownConversation(id);
  if (c === undefined) return true;
  return c.messageCount > (c.preparedBy === undefined ? 1 : 0);
}

/**
 * Closes the secret conversation `id`, named `title`: asks first when it holds something, then
 * wipes it, with a toast that says so. Answers false when the person kept it open. Throws the
 * backend's refusal (a running turn) for the menu to show.
 */
export async function closeSecret(id: string, title: string): Promise<boolean> {
  if (!(await wipeSecret(id, title))) return false;
  wiped([id]);
  return true;
}

/** As `closeSecret`, with no toast: the caller says it once for several (`wiped`). */
export async function wipeSecret(id: string, title: string): Promise<boolean> {
  const family = await confirmWipe(id, title);
  if (family === null) return false;
  await deleteConversation(id);
  forgetSecrets(family);
  return true;
}

/**
 * Asks whether to wipe `id` when it holds something (any way of closing or ending it). Answers
 * the ids that go with it (itself first, then the conversations started from it) for
 * `forgetSecrets` once the backend dropped them; null when the person kept it open.
 */
export async function confirmWipe(id: string, title: string): Promise<string[] | null> {
  const family = [id, ...childrenOf(id).map((c) => c.id)];
  if (holdsContent(id) && !(await askWipe({ id, title, children: family.length - 1 }))) return null;
  return family;
}

/** Wiped secret conversations: one toast, with no title and no Undo. */
export function wiped(ids: readonly string[]): void {
  if (ids.length === 0) return;
  toasts.pushView(toastOwner, `wiped:${ids.join(",")}`, cvt("toast.from"), { text: scvCount("wiped", ids.length) }, null);
}

const toastOwner = {};

/** The shell's own traces of secret conversations the backend dropped: their drafts, attachments, and the open view. */
export function forgetSecrets(ids: readonly string[]): void {
  for (const id of ids) forgetSecret(id);
}

/** The shell's own traces of a secret conversation the backend dropped: its draft, and the open view. */
export function forgetSecret(id: string): void {
  dropDraft(id);
  draftImages.drop(id);
  draftFiles.drop(id);
  if (conversationParam() === id) navigate(withConversation(null));
}
