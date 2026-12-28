// Export conversation, from the ⋯ menu, a list row's right-click menu and the header's: the server
// gives the conversation as a document (`conversation.export`, redacted, long tool results cut) and
// the file name to offer; the shell saves it as pretty-printed JSON, for a reviewer to read (e.g.
// attached to a pull request). Saved as a download (Blob + `<a download>`), in the browser and in
// the app's webview alike: the app's dialog plugin may only open files, and nothing writes one.

import type { ConversationExportResult } from "@bindings/ConversationExportResult";
import { RpcFailure, codes } from "../api/rpc";
import { cvt } from "./conversationStrings";

/** What an export needs: the call, the save, and the shell's words for a failure. */
export interface ExportDeps {
  fetch: (id: string) => Promise<ConversationExportResult>;
  save: (text: string, fileName: string) => void;
  explain: (error: unknown) => string;
}

export type ExportOutcome = { kind: "saved"; fileName: string } | { kind: "failed"; error: string };

/** The file's text: the document as JSON, two spaces deep, ending in a newline. */
export function exportText(result: ConversationExportResult): string {
  return `${JSON.stringify(result.document, null, 2)}\n`;
}

/** What a failed export says: an unknown conversation in words, else `explain`. */
export function exportFailure(error: unknown, explain: (error: unknown) => string): string {
  if (error instanceof RpcFailure && error.code === codes.notFound) return cvt("export.gone");
  return explain(error);
}

/** Fetches conversation `id`'s document and saves it under the server's file name. */
export async function exportConversationTo(id: string, deps: ExportDeps): Promise<ExportOutcome> {
  try {
    const result = await deps.fetch(id);
    deps.save(exportText(result), result.suggestedFileName);
    return { kind: "saved", fileName: result.suggestedFileName };
  } catch (error) {
    return { kind: "failed", error: exportFailure(error, deps.explain) };
  }
}

/** Saves `text` as file `fileName` through a download, in `doc` (the page's by default). */
export function saveAsDownload(text: string, fileName: string, doc: Document = document): void {
  const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  const link = doc.createElement("a");
  link.href = url;
  link.download = fileName;
  link.hidden = true;
  doc.body.append(link);
  try {
    link.click();
  } finally {
    link.remove();
    // The download has taken the bytes once the click returns; a later tick frees them safely.
    setTimeout(() => { URL.revokeObjectURL(url); }, 0);
  }
}
