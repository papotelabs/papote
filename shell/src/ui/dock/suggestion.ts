// Whether the composer offers the suggested next message (see NextMessage.tsx). Pure and apart from
// the component, so test/nextMessage.test.ts runs without a DOM.

import type { Conversation } from "@bindings/Conversation";

/** The suggestion to offer, or null: none, not the person's turn, text already typed, or hidden. */
export function offeredSuggestion(conversation: Pick<Conversation, "id" | "state" | "nextMessage">, draft: string, hiddenText: string | undefined): string | null {
  const text = conversation.nextMessage?.trim() ?? "";
  if (text === "") return null;
  if (conversation.state !== "your-turn" && conversation.state !== "done") return null;
  if (draft.trim() !== "") return null;
  return hiddenText === text ? null : text;
}
