// The draft images and the sent images' cache of the running shell, bound to its one connection
// and the page's decoder; and whether a conversation's model takes images, from the agent chip's
// options (`conversation.choices`), as `takesEffort` is read.

import type { Conversation } from "@bindings/Conversation";
import { conflictReason } from "../api/errorData";
import { RpcFailure, codes } from "../api/rpc";
import { createAttachmentCache } from "./attachmentCache";
import { choices } from "./choices";
import { connection, messageOf } from "./client";
import { createDraftImages, type Admit } from "./draftImages";
import { browserCodec } from "./imageCodec";
import { cannotRead } from "./images";
import { providerLabel, takesImages } from "./pame";

/** A refused `attachment.add` in words for its thumbnail. */
export function addErrorText(error: unknown): string {
  if (error instanceof RpcFailure) {
    switch (error.code) {
      case codes.invalidParams: {
        const why = error.message.replace(/^invalid:\s*/, "");
        return why.charAt(0).toUpperCase() + why.slice(1);
      }
      case codes.conflict:
        return conflictReason(error) === "ended" ? "This conversation has ended." : messageOf(error);
      case codes.notFound:
        return "This conversation is no longer found.";
    }
  }
  return messageOf(error);
}

export const draftImages = createDraftImages({
  codec: browserCodec,
  add: (params) => connection.request("attachment.add", params),
  remove: (attachment) => connection.request("attachment.remove", { attachment }),
  errorText: addErrorText,
});

export const attachmentCache = createAttachmentCache((conversation, attachment) =>
  connection.request("attachment.get", { conversation, attachment }));

/** Whether the conversation's model reads images; when not, the words that refuse them. */
export function admitImages(conversation: Pick<Conversation, "provider" | "model">): Admit {
  const options = choices.options;
  if (takesImages(options, conversation)) return { ok: true };
  return { ok: false, reason: cannotRead(providerLabel(options, conversation.provider)) };
}
