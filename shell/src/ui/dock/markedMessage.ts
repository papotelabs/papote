// A user message the person did not write, told from theirs by the core's markers: one another
// conversation's agent sent (incomingMessage.ts), a notice Papote wrote, or the start notice of a
// secret conversation (both papoteNotice.ts). Read by
// MessageView.tsx for its bubble and QueuedMessages.tsx for a queued one. Pure.

import type { Message } from "@bindings/Message";
import { parseIncoming, type IncomingMessage } from "./incomingMessage";
import { parseNotice, parseSecretNotice, type PapoteNotice } from "./papoteNotice";

export type MarkedMessage =
  | { kind: "incoming"; message: IncomingMessage }
  | { kind: "notice"; notice: PapoteNotice }
  /** The notice a secret conversation starts with: its body. */
  | { kind: "secret"; body: string };

/** `m` read as a sent message or a notice: a user message of one text block only; null otherwise. */
export function markedOf(m: Message): MarkedMessage | null {
  const [only, ...more] = m.blocks;
  if (m.role !== "user" || only?.type !== "text" || more.length > 0) return null;
  const secret = parseSecretNotice(only.text);
  if (secret !== null) return { kind: "secret", body: secret };
  const notice = parseNotice(only.text);
  if (notice !== null) return { kind: "notice", notice };
  const message = parseIncoming(only.text);
  return message === null ? null : { kind: "incoming", message };
}

/** The sent message `k` holds, if it is one. */
export function incomingIn(k: MarkedMessage | null): IncomingMessage | null {
  return k?.kind === "incoming" ? k.message : null;
}

/** The notice `k` holds, if it is one. */
export function noticeIn(k: MarkedMessage | null): PapoteNotice | null {
  return k?.kind === "notice" ? k.notice : null;
}

/** The body of the secret conversation's start notice `k` holds, if it is one. */
export function secretNoticeIn(k: MarkedMessage | null): string | null {
  return k?.kind === "secret" ? k.body : null;
}
