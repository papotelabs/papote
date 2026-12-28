// Export conversation as the menus run it: the call, the download, and a toast saying how it went
// (the pure steps: conversationExport.ts).

import { exportConversation, messageOf } from "./client";
import { exportConversationTo, saveAsDownload } from "./conversationExport";
import { toasts } from "./toasts";

/** What signs the shell's own toasts. */
const FROM = "Papote";
const owner = {};

/** Exports conversation `id` to a file, saying in a toast where it went or why it could not. */
export async function exportWithToast(id: string): Promise<void> {
  const outcome = await exportConversationTo(id, { fetch: exportConversation, save: saveAsDownload, explain: messageOf });
  const view = outcome.kind === "saved"
    ? { text: `Conversation exported as ${outcome.fileName}.` }
    : { text: `The conversation could not be exported: ${outcome.error}`, tone: "danger" as const, cause: outcome.error };
  toasts.pushView(owner, `export:${id}`, FROM, view, null);
}
