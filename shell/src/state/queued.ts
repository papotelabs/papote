// The person's queued messages: sent while a turn runs or waits on a card, `conversation.send`
// saves them `queued` (its answer `{ queued }`) and the model reads them as soon as its provider
// allows. Reading one sends `null` at `["messages", <queued id>]`, then the read message,
// `complete`, under a new id where the model read it; both land in one frame of patches
// (api/topics.ts), so the queued one never shows beside its read copy. Until then
// `conversation.unqueue` takes one back (its images are unsent attachments again; a notice from
// Papote or another agent's message is only removed, never put in the draft), and on the
// person's turn (after a restart) `conversation.sendQueued` starts a turn from those left.
// These rules are pure; the requests are in client.ts and the view is ui/dock/QueuedMessages.tsx.

import type { Block } from "@bindings/Block";
import type { ConversationState } from "@bindings/ConversationState";
import type { Message } from "@bindings/Message";
import { RpcFailure, codes } from "../api/rpc";
import { compareText } from "./compare";
import { cvt } from "./conversationStrings";
import type { RestoredFile } from "./draftFiles";
import type { RestoredImage } from "./draftImages";
import { ulidOf } from "./format";

/**
 * A value of the snapshot's `messages`: a patch sets `null` where a queued message left (read
 * or taken back), which reads as absent.
 */
export type MessageSlot = Message | null | undefined;

/** An image block of a message. */
export type ImageBlock = Extract<Block, { type: "image" }>;

/** A file block of a message (any type but an image). */
export type FileBlock = Extract<Block, { type: "file" }>;

/** Whether `m` is in the conversation's record: present and not waiting in the queue. */
export function isRecorded(m: MessageSlot): m is Message {
  return m !== null && m !== undefined && m.status !== "queued";
}

/** The ids of the messages the timeline draws: neither left (`null`) nor queued. */
export function recordedIds(messages: Readonly<Record<string, MessageSlot>>): string[] {
  return Object.keys(messages).filter((id) => isRecorded(messages[id]));
}

/** The messages present (not `null`), for what reads them all. */
export function presentMessages(messages: Readonly<Record<string, MessageSlot>>): Message[] {
  return Object.values(messages).filter((m): m is Message => m !== null && m !== undefined);
}

/** The queued messages, oldest first: the order the model reads them in. */
export function queuedOf(messages: Readonly<Record<string, MessageSlot>>): Message[] {
  return Object.values(messages)
    .filter((m): m is Message => m?.status === "queued")
    .sort((a, b) => compareText(ulidOf(a.id), ulidOf(b.id)));
}

/**
 * What Send does in this state: start a turn (`send`), queue the message in the turn under way
 * (`queue`), or nothing (`null`, an ended conversation).
 */
export function sendMode(state: ConversationState): "send" | "queue" | null {
  switch (state) {
    case "your-turn":
    case "done":
      return "send";
    case "working":
    case "needs-you":
    case "interrupted":
      return "queue";
    case "ended":
      return null;
  }
}

/**
 * Whether queued messages were left on the person's turn (a restart cut the turn they waited
 * in): they are offered with Send, which starts a turn from them.
 */
export function leftWaiting(state: ConversationState, queued: readonly Message[]): boolean {
  return queued.length > 0 && sendMode(state) === "send";
}

/** A message's text, its text blocks joined as the composer would hold them. */
export function textOf(m: Message): string {
  return m.blocks.flatMap((b) => (b.type === "text" ? [b.text] : [])).join("\n\n");
}

/** A message's images, in order. */
export function imagesOf(m: Message): ImageBlock[] {
  return m.blocks.filter((b): b is ImageBlock => b.type === "image");
}

/** A message's files that are not images, in order. */
export function filesOf(m: Message): FileBlock[] {
  return m.blocks.filter((b): b is FileBlock => b.type === "file");
}

/**
 * The composer's text once a cancelled message comes back into it: the message's text before
 * what the person has typed since, so nothing is lost.
 */
export function draftWithTakenBack(draft: string, taken: string): string {
  if (taken.trim() === "") return draft;
  if (draft.trim() === "") return taken;
  return `${taken}\n\n${draft}`;
}

/** What taking a queued message back needs: the request, the draft and its images. */
export interface TakeBackPorts {
  unqueue(conversation: string, message: string): Promise<void>;
  draftOf(conversation: string): string;
  setDraft(conversation: string, text: string): void;
  /** Puts the images back into the draft; answers the keys of those kept, in order. */
  restoreImages(conversation: string, images: readonly RestoredImage[]): string[];
  /** Puts the files back into the draft, ready, in order. */
  restoreFiles(conversation: string, files: readonly RestoredFile[]): void;
  /** An image's `data:` URL, or null when it cannot be read now. */
  imageSrc(conversation: string, attachment: string): Promise<string | null>;
  showImage(conversation: string, key: string, src: string): void;
}

/**
 * Cancels queued message `m` and brings it back into the composer: its text before what was typed
 * since, its images as ready thumbnails (drawn once their bytes are read), its files as ready chips. Rejects with the
 * request's failure, the composer untouched, when it can no longer be taken back.
 */
export async function takeBack(m: Message, ports: TakeBackPorts): Promise<void> {
  const conversation = m.conversationId;
  await ports.unqueue(conversation, m.id);
  ports.setDraft(conversation, draftWithTakenBack(ports.draftOf(conversation), textOf(m)));
  const images = imagesOf(m);
  const keys = ports.restoreImages(
    conversation,
    images.map((b) => ({ attachment: b.attachment, mime: b.mime, width: b.width, height: b.height, src: null })),
  );
  ports.restoreFiles(conversation, filesOf(m).map((b) => ({ attachment: b.attachment, name: b.name, path: b.path, size: b.size })));
  await Promise.all(keys.map(async (key, i) => {
    const image = images[i];
    if (image === undefined) return;
    const src = await ports.imageSrc(conversation, image.attachment);
    if (src !== null) ports.showImage(conversation, key, src);
  }));
}

/**
 * A failed Cancel in words for the person: `-32002` means the agent was already handed the
 * message (or read it); any other failure in `fallback`'s words.
 */
export function unqueueErrorText(error: unknown, agent: string, fallback: (error: unknown) => string): string {
  if (error instanceof RpcFailure && error.code === codes.conflict) return cvt("queued.alreadySent", { agent });
  return cvt("queued.cancelFailed", { message: fallback(error) });
}
