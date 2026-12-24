// The bytes of a file a `file` card shows that is no image (`papote.show_file`): read in slices of
// at most 4 MiB from `attachment.getFile` until one is complete, then saved through a download
// (Blob + `<a download>`, as conversationExport.ts does). Pure but for the ports it is given, so
// the rules are tested without a connection or a page.

import type { AttachmentGetFileParams } from "@bindings/AttachmentGetFileParams";
import type { AttachmentGetFileResult } from "@bindings/AttachmentGetFileResult";
import { isRecord } from "../api/patch";
import { connection } from "./client";

/** Slices asked at most: 50 MB in 4 MiB slices is 13; this only stops a server that never completes. */
const MAX_SLICES = 64;

/** Decodes standard base64 to bytes; null when the text is not base64. */
export function bytesOfBase64(data: string): Uint8Array | null {
  try {
    const raw = atob(data);
    const out = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
    return out;
  } catch {
    return null;
  }
}

/**
 * Every slice of a file, joined. Rejects with an `Error` when the server's answer does not read,
 * moves backwards or never completes; with the request's own failure otherwise.
 */
export async function fetchFileBytes(
  request: (params: AttachmentGetFileParams) => Promise<AttachmentGetFileResult>,
  conversation: string,
  attachment: string,
): Promise<Uint8Array> {
  const parts: Uint8Array[] = [];
  let offset = 0;
  for (let i = 0; i < MAX_SLICES; i++) {
    const slice: unknown = await request({ conversation, attachment, ...(offset > 0 ? { offset } : {}) });
    if (!isRecord(slice) || typeof slice.data !== "string" || typeof slice.complete !== "boolean" || slice.offset !== offset) {
      throw new Error("The server's answer did not read as a part of the file");
    }
    const bytes = bytesOfBase64(slice.data);
    if (bytes === null) throw new Error("The file's bytes did not decode");
    parts.push(bytes);
    offset += bytes.length;
    if (slice.complete) return joined(parts, offset);
    if (bytes.length === 0) break;
  }
  throw new Error("The file did not end");
}

function joined(parts: readonly Uint8Array[], size: number): Uint8Array {
  const out = new Uint8Array(size);
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

/** Saves `bytes` as file `name` through a download, in `doc` (the page's by default). */
export function saveBytesAsDownload(bytes: Uint8Array, name: string, mime: string, doc: Document = document): void {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: mime }));
  const link = doc.createElement("a");
  link.href = url;
  link.download = name;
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

/** The file of `conversation`'s attachment, downloaded as `name`. Rejects as `fetchFileBytes` does. */
export async function downloadShownFile(conversation: string, attachment: string, name: string, mime: string): Promise<void> {
  const bytes = await fetchFileBytes((params) => connection.request("attachment.getFile", params), conversation, attachment);
  saveBytesAsDownload(bytes, name, mime);
}
