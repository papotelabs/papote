// The copies of the conversation side's menus that are more than a string (dockMenus.ts): a
// command's saved output, read a page at a time with `conversation.output`, and an image, as a PNG
// (what a clipboard takes everywhere). A failure is said in a toast, as textMenu.ts's Copy. An
// output longer than MAX_COPY_LINES is copied cut, and a toast says so.

import type { OutputPage } from "@bindings/OutputPage";
import { connection, messageOf } from "../../state/client";
import { OUTPUT_PAGE_LINES, neighbours } from "../../state/command";
import { dmt, type DockMenuKey } from "../../state/dockMenuStrings";
import { toasts } from "../../state/toasts";
import { mt } from "../lib/menuStrings";
import { copyText } from "../lib/textMenu";

const owner = {};
function failed(key: DockMenuKey, error: unknown): void {
  toasts.pushView(owner, "clipboard", mt("error.from"), { text: dmt(key, { message: messageOf(error) }), tone: "danger", cause: messageOf(error) }, null);
}

/** The most lines a copy takes: ten pages. */
export const MAX_COPY_LINES = 10 * OUTPUT_PAGE_LINES;

/** What `readOutput` read: the text, its lines, and how many the output has. */
export interface OutputRead {
  text: string;
  lines: number;
  total: number;
}

/**
 * The pages of the saved output `output`, joined, up to MAX_COPY_LINES. Stops too at a page that
 * does not move on, so a server whose `next` never ends cannot keep it reading.
 */
export async function readOutput(conversation: string, output: string): Promise<OutputRead> {
  const parts: string[] = [];
  let lines = 0;
  let total = 0;
  let range: { from: number; to: number } | null = { from: 1, to: OUTPUT_PAGE_LINES };
  while (range !== null && lines < MAX_COPY_LINES) {
    const from: number = range.from;
    const to = Math.min(range.to, from + MAX_COPY_LINES - lines - 1);
    const page: OutputPage = await connection.request("conversation.output", { conversation, output, from, to });
    total = page.totalLines;
    if (page.to < from) break;
    parts.push(page.text.endsWith("\n") || page.text === "" ? page.text : `${page.text}\n`);
    lines += page.to - from + 1;
    range = neighbours(page).next;
    if (range !== null && range.from <= from) break;
  }
  return { text: parts.join(""), lines, total: Math.max(total, lines) };
}

/** Puts a command's saved output on the clipboard, cut at MAX_COPY_LINES (said in a toast). */
export async function copyOutput(conversation: string, output: string): Promise<void> {
  let read: OutputRead;
  try {
    read = await readOutput(conversation, output);
  } catch (error) {
    failed("error.output", error);
    return;
  }
  const copied = await copyText(read.text);
  if (copied && read.lines < read.total) {
    toasts.pushView(owner, "clipboard", mt("error.from"), { text: dmt("output.cut", { lines: read.lines, total: read.total }) }, null);
  }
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
