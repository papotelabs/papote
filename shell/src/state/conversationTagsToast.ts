// Remove tag as a tag's right-click menu runs it: the whole list minus that tag goes to
// `conversation.setTags`, and only a failure is said, in a toast (the list and the header update
// from the server's patch). The pure steps: conversationTags.ts.

import { messageOf, setConversationTags } from "./client";
import { submitConversationTags, withoutTag } from "./conversationTags";
import { dmt } from "./dockMenuStrings";
import { toasts } from "./toasts";

/** What signs the shell's own toasts. */
const FROM = "Papote";
const owner = {};

/** Removes `tag` from conversation `id`'s `tags`, saying in a toast why it could not. */
export async function removeTagWithToast(id: string, tags: readonly string[], tag: string): Promise<void> {
  const outcome = await submitConversationTags(id, withoutTag(tags, tag), setConversationTags, messageOf);
  if (outcome.kind === "done") return;
  toasts.pushView(owner, `tags:${id}`, FROM, { text: dmt("tags.removeFailed", { tag, message: outcome.error }), tone: "danger", cause: outcome.error }, null);
}
