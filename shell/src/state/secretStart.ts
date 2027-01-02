// Starting a secret conversation (the New menu's "New secret conversation"): `conversation.create`
// with `secret: true`, then it opens. The backend adds the start notice itself. A refusal (a
// provider that cannot run one: Gemini CLI, Codex) is said as the backend words it, in a toast.

import { createConversation, messageOf } from "./client";
import { scv } from "./secretConvStrings";
import { conversationHref, navigate } from "./router";
import { toasts } from "./toasts";

const owner = {};

/** Creates a secret conversation in `workspace` (null: outside any) and opens it; a failure is toasted, never thrown. */
export async function startSecretConversation(workspace: string | null): Promise<void> {
  try {
    const id = await createConversation(workspace, undefined, undefined, true);
    navigate(conversationHref(workspace, id, workspace));
  } catch (error) {
    const message = messageOf(error);
    toasts.pushView(owner, "secret-start", "Papote", { text: scv("start.failed", { message }), tone: "danger", cause: message }, null);
  }
}
