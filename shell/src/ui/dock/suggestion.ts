// Whether the composer offers the suggested next message (see NextMessage.tsx), whether it says a
// plugin proposed the conversation (ProposedNote.tsx), and whether the conversation shows the
// review of what an agent prepared in the composer's place (ReviewPanel.tsx). Pure and apart from
// the components, so test/nextMessage.test.ts, test/proposedNote.test.ts and
// test/reviewPanel.test.ts run without a DOM.

import type { Conversation } from "@bindings/Conversation";
import type { PreparedBy } from "@bindings/PreparedBy";
import { sendMode } from "../../state/queued";

/** What the review panel is about: who prepared the conversation, and the task as prepared. */
export interface PreparedReview {
  by: PreparedBy;
  task: string;
}

/**
 * The review of a conversation an agent prepared (`papote.call_agent`, mode `new`), while its task
 * is unsent: it holds no message, the task waits in `nextMessage` (the server clears it on the
 * first send, and keeps `preparedBy`), and a message would start a turn. Null for any other
 * conversation, once sent, and while it is ended (its foot offers Reopen).
 */
export function preparedReview(conversation: Pick<Conversation, "preparedBy" | "nextMessage" | "messageCount" | "state">): PreparedReview | null {
  const by = conversation.preparedBy;
  const task = conversation.nextMessage ?? "";
  if (by === undefined || task.trim() === "" || conversation.messageCount !== 0) return null;
  return sendMode(conversation.state) === "send" ? { by, task } : null;
}

/**
 * The suggestion to offer, or null: none, not the person's turn, text already typed, or hidden.
 * Never the task of a conversation an agent prepared: its review panel holds it.
 */
export function offeredSuggestion(
  conversation: Pick<Conversation, "id" | "state" | "nextMessage"> & Partial<Pick<Conversation, "preparedBy" | "messageCount">>,
  draft: string,
  hiddenText: string | undefined,
): string | null {
  const text = conversation.nextMessage?.trim() ?? "";
  if (text === "") return null;
  if (conversation.state !== "your-turn" && conversation.state !== "done") return null;
  if (conversation.preparedBy !== undefined && (conversation.messageCount ?? 0) === 0) return null;
  if (draft.trim() !== "") return null;
  return hiddenText === text ? null : text;
}

/**
 * A plugin's proposal still unsent (`conversation.propose`): the plugin that proposed it and its
 * task, while the conversation holds no message and the task waits in `nextMessage` (the server
 * clears it on the first send). Null for any other conversation, or once sent.
 */
export function proposedTask(conversation: Pick<Conversation, "proposedBy" | "nextMessage" | "messageCount">): { plugin: string; task: string } | null {
  const plugin = conversation.proposedBy;
  const task = conversation.nextMessage ?? "";
  if (plugin === undefined || plugin === "" || task.trim() === "" || conversation.messageCount > 0) return null;
  return { plugin, task };
}

/**
 * Whether an agent prepared it or a plugin proposed it and its task waits to be sent: its state
 * chip says "Not sent" in place of "Your turn" (Dock.tsx's StateChip), its state unchanged.
 */
export function taskUnsent(conversation: Pick<Conversation, "preparedBy" | "proposedBy" | "nextMessage" | "messageCount" | "state">): boolean {
  if (conversation.state !== "your-turn") return false;
  return preparedReview(conversation) !== null || proposedTask(conversation) !== null;
}
