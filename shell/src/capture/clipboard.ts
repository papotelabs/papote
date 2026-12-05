// The capture as a PNG on the clipboard (wiki: Screenshot plugin, "3. ui-capture", 4): the
// browser's `navigator.clipboard.write`, an image and nothing else (a message box takes the words,
// not the picture, from a clipboard holding both). The Tauri fallback for a WebView without it is
// for the desktop route, not built.

import { captureText } from "./strings";

/** `canvas` as a PNG. */
export function toPng(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob === null) reject(new Error(captureText("error.png")));
      else resolve(blob);
    }, "image/png");
  });
}

/** What `copyImage` needs of the page: the real one, or a test's. */
export interface ClipboardHost {
  clipboard: { write?: (items: ClipboardItem[]) => Promise<void> } | undefined;
  makeItem: ((items: Record<string, Blob>) => ClipboardItem) | null;
}

function pageHost(): ClipboardHost {
  return {
    clipboard: typeof navigator === "undefined" ? undefined : navigator.clipboard,
    makeItem: typeof ClipboardItem === "undefined" ? null : (items) => new ClipboardItem(items),
  };
}

/** Puts `png` on the clipboard; throws an error saying why it could not, in the person's words. */
export async function copyImage(png: Blob, host: ClipboardHost = pageHost()): Promise<void> {
  const write = host.clipboard?.write?.bind(host.clipboard);
  if (write === undefined || host.makeItem === null) throw new Error(captureText("error.noClipboard"));
  try {
    await write([host.makeItem({ "image/png": png })]);
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new Error(captureText("error.clipboard", { reason }), { cause: error });
  }
}
