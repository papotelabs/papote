// Export conversation as the menus run it: the call, the download, and a toast saying how it went
// (the pure steps: conversationExport.ts). The file goes through the browser's download, so the
// shell knows its name, never its folder: the toast says the downloads, not a path.

import { exportConversation, messageOf } from "./client";
import { exportConversationTo, saveAsDownload } from "./conversationExport";
import { cvt } from "./conversationStrings";
import { toasts } from "./toasts";

const owner = {};

/** Exports conversation `id` to a file, saying in a toast where it went or why it could not. */
export async function exportWithToast(id: string): Promise<void> {
  const outcome = await exportConversationTo(id, { fetch: exportConversation, save: saveAsDownload, explain: messageOf });
  const view = outcome.kind === "saved"
    ? { text: cvt("export.saved", { file: outcome.fileName }) }
    : { text: cvt("export.failed", { message: outcome.error }), tone: "danger" as const, cause: outcome.error };
  toasts.pushView(owner, `export:${id}`, cvt("toast.from"), view, null);
}
