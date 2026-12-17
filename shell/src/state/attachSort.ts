// What a paste, a drop or the paperclip brings, sorted for the draft: the images (by their first
// bytes, as draftImages.ts reads them) go to the image thumbnails, anything else to the file chips
// (draftFiles.ts). Pure, but for reading each file's first bytes.

import { sniffMime, type ClipboardLike } from "./images";

/** A clipboard item, as `DataTransferItem` has it. */
export interface ClipboardItemLike {
  readonly kind: string;
  getAsFile(): File | null;
}

/** What a paste reads: a `DataTransfer`'s text, files and items. */
export interface PasteLike extends ClipboardLike {
  readonly items?: ArrayLike<ClipboardItemLike>;
}

/**
 * The files a paste attaches. Files copied in the system's file manager (Ctrl+C in Explorer) come
 * as its files, or as its items of kind `file` when the files list is empty. When the clipboard
 * holds text too, the text wins over images (an office program's copy offers a picture of the
 * text beside it) and only the other files are taken.
 */
export function pastedAttachments(clipboard: PasteLike): Blob[] {
  let files: Blob[] = Array.from(clipboard.files);
  if (files.length === 0 && clipboard.items) {
    files = Array.from(clipboard.items).flatMap((item) => {
      if (item.kind !== "file") return [];
      const file = item.getAsFile();
      return file ? [file] : [];
    });
  }
  if (clipboard.getData("text/plain") === "") return files;
  return files.filter((f) => !f.type.startsWith("image/"));
}

/** Whether the blob's first bytes are one of the four image types; a blob that cannot be read is not. */
async function isImage(blob: Blob): Promise<boolean> {
  try {
    return sniffMime(new Uint8Array(await blob.slice(0, 16).arrayBuffer())) !== null;
  } catch {
    return false;
  }
}

/** `blobs` split into images and other files, each in its order. */
export async function sortAttachments(blobs: readonly Blob[]): Promise<{ images: Blob[]; files: Blob[] }> {
  const kinds = await Promise.all(blobs.map(isImage));
  return {
    images: blobs.filter((_, i) => kinds[i] === true),
    files: blobs.filter((_, i) => kinds[i] !== true),
  };
}
