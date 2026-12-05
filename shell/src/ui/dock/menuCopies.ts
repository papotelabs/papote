// The copies of the conversation side's menus that are more than a string (dockMenus.ts): a
// command's whole saved output, read a page at a time with `conversation.output`, and an image, as
// a PNG (what a clipboard takes everywhere). A failure is said in a toast, as textMenu.ts's Copy.

import type { OutputPage } from "@bindings/OutputPage";
import { connection, messageOf } from "../../state/client";
import { OUTPUT_PAGE_LINES, neighbours } from "../../state/command";
import { dmt, type DockMenuKey } from "../../state/dockMenuStrings";
import { toasts } from "../../state/toasts";
import { mt } from "../lib/menuStrings";
import { copyText } from "../lib/textMenu";

const owner = {};
function failed(key: DockMenuKey, error: unknown): void {
  toasts.pushView(owner, "clipboard", mt("error.from"), { text: dmt(key, { message: messageOf(error) }), tone: "danger" }, null);
}

/** Every page of the saved output `output`, joined. */
async function readOutput(conversation: string, output: string): Promise<string> {
  const parts: string[] = [];
  let range: { from: number; to: number } | null = { from: 1, to: OUTPUT_PAGE_LINES };
  while (range !== null) {
    const page: OutputPage = await connection.request("conversation.output", { conversation, output, from: range.from, to: range.to });
    parts.push(page.text.endsWith("\n") || page.text === "" ? page.text : `${page.text}\n`);
    range = neighbours(page).next;
  }
  return parts.join("");
}

/** Puts a command's whole saved output on the clipboard. */
export async function copyOutput(conversation: string, output: string): Promise<void> {
  let text: string;
  try {
    text = await readOutput(conversation, output);
  } catch (error) {
    failed("error.output", error);
    return;
  }
  await copyText(text);
}

/** The image at `src` (a data URL) as a PNG. */
async function pngOf(src: string): Promise<Blob> {
  const img = new Image();
  img.src = src;
  await img.decode();
  const canvas = document.createElement("canvas");
  canvas.width = img.naturalWidth;
  canvas.height = img.naturalHeight;
  canvas.getContext("2d")?.drawImage(img, 0, 0);
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => { if (blob) resolve(blob); else reject(new Error(dmt("error.png"))); }, "image/png");
  });
}

/** Puts the image at `src` on the clipboard. */
export async function copyImageAt(src: string): Promise<void> {
  try {
    if (typeof ClipboardItem === "undefined") throw new Error(dmt("error.noImageClipboard"));
    const png = await pngOf(src);
    await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
  } catch (error) {
    failed("error.image", error);
  }
}
