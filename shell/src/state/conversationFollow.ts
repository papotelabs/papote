// Following a `conversation:` link (wiki: Automated notes, "Conversation links"): the chip of a
// message, a card's text or a `ui-markdown`. Unlike a plugin's link or a `show:` one
// (state/showFollow.ts), it does not keep the open conversation: it goes to the entry address,
// which opens the linked one in its place (ui/App.tsx's Entry), or says it could not be opened.

import { conversationAddress, type ConversationLink } from "./conversationLink";
import { navigate } from "./router";

/** Opens the conversation `link` names, at its message when it names one. */
export function followConversation(link: ConversationLink): void {
  navigate(conversationAddress(link));
}
