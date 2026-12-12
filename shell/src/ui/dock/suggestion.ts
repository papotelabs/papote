// Whether the composer offers the suggested next message (see NextMessage.tsx), and whether it says
// a plugin proposed the conversation (ProposedNote.tsx). Pure and apart from the components, so
// test/nextMessage.test.ts and test/proposedNote.test.ts run without a DOM.

import type { Conversation } from "@bindings/Conversation";

/** The suggestion to offer, or null: none, not the person's turn, text already typed, or hidden. */
export function offeredSuggestion(conversation: Pick<Conversation, "id" | "state" | "nextMessage">, draft: string, hiddenText: string | undefined): string | null {
  const text = conversation.nextMessage?.trim() ?? "";
  if (text === "") return null;
  if (conversation.state !== "your-turn" && conversation.state !== "done") return null;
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
