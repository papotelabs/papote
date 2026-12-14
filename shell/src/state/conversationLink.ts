// `conversation:` links (wiki: Automated notes, "Conversation links"): `conversation:<id>`, with an
// optional `#m_<id>` for one message. The scheme is the core's own: the shell reads it here, with
// no owner, no `link.resolve` and nothing fetched to draw its chip, as it reads `show:`
// (state/showLink.ts); state/conversationFollow.ts opens it. Pure.
//
// - `<id>`: a conversation id as the address reads one (state/routes.ts's CONVERSATION_ID), at
//   most CONVERSATION_ID_MAX characters.
// - `#m_<id>`: optional, a message id; a second `#`, or anything else after it, makes the link invalid.
// - An invalid link is no link: it stays text where it was written.

import { CONVERSATION_ID } from "./routes";

/** The scheme, as the core reserves it. */
export const CONVERSATION_SCHEME = "conversation";
/** Longest conversation id read: `c_` and 64 characters. */
export const CONVERSATION_ID_MAX = 66;

/** A `conversation:` link, read: the conversation, and the message to bring into view (null: none). */
export interface ConversationLink {
  id: string;
  message: string | null;
}

const PREFIX = /^conversation:/i;
const MESSAGE_ID = /^m_[0-9A-Za-z]{1,64}$/;

/** Whether `link` is written with the `conversation:` scheme, valid or not. */
export function isConversationScheme(link: string): boolean {
  return PREFIX.test(link);
}

/** `link` read as a `conversation:` link; null when it is not one or breaks a rule (it then stays text). */
export function parseConversationLink(link: string): ConversationLink | null {
  if (!isConversationScheme(link)) return null;
  const rest = link.slice(CONVERSATION_SCHEME.length + 1);
  const hash = rest.indexOf("#");
  const id = hash < 0 ? rest : rest.slice(0, hash);
  const message = hash < 0 ? null : rest.slice(hash + 1);
  if (id.length > CONVERSATION_ID_MAX || !CONVERSATION_ID.test(id)) return null;
  if (message !== null && !MESSAGE_ID.test(message)) return null;
  return { id, message };
}

/**
 * Where `link` leads: the entry address `/c/<id>[#m_<id>]` (wiki: URL format), which finds the
 * conversation's workspace and replaces itself with `/w/<slug>?c=<id>`.
 */
export function conversationAddress(link: ConversationLink): string {
  const path = `/c/${encodeURIComponent(link.id)}`;
  return link.message === null ? path : `${path}#${link.message}`;
}
