// What `ui-copy-button` and `ui-code-block` decide apart from drawing (wiki: UI lib gaps › Copy):
// the grant a view needs, the text cut to its limit, the write and what it says when it fails, and
// the words the shell draws when the view gave none.

import { COPY_TEXT_MAX, type CopyErrorCode } from "@papote/plugin";

/** The host grant a view needs to put text on the clipboard. */
export const COPY_GRANT = "clipboard.write";

/** How long a button says "Copied" after a copy. */
export const COPIED_MS = 2000;

/** Why a copy did not happen. */
export interface CopyFailure {
  code: CopyErrorCode;
  message: string;
}

/** The shell's words, used when the view gave none. */
export const COPY_WORDS = {
  copy: "Copy",
  copied: "Copied",
  "no-permission": "This plugin may not use the clipboard.",
  "clipboard-failed": "Could not copy: the clipboard refused it.",
} as const;

/** The failure of a clipboard that refused or threw, in the shell's words. */
export function clipboardFailed(): CopyFailure {
  return { code: "clipboard-failed", message: COPY_WORDS["clipboard-failed"] };
}

/** `value` as a text to copy: a string, cut to {@link COPY_TEXT_MAX} characters; anything else is empty. */
export function copyTextOf(value: unknown): string {
  return typeof value === "string" ? value.slice(0, COPY_TEXT_MAX) : "";
}

/** Whether a grant, as the core serves it (`PluginView.host`), allows a copy. */
export function mayCopy(host: readonly string[] | undefined): boolean {
  return host?.includes(COPY_GRANT) === true;
}

/** The part of the browser's clipboard a copy uses. */
export interface TextClipboard {
  writeText(text: string): Promise<void>;
}

/**
 * Puts `text` on `clipboard` when the grant allows it; `null` when it is there, else why not. It
 * never rejects. Call it from the person's press: the browser wants the gesture.
 */
export async function copyWithGrant(host: readonly string[] | undefined, text: string, clipboard: TextClipboard | undefined): Promise<CopyFailure | null> {
  if (!mayCopy(host)) return { code: "no-permission", message: COPY_WORDS["no-permission"] };
  return copyShown(text, clipboard);
}

/**
 * Puts on `clipboard` a `text` the shell itself draws and the person could select and copy (a code
 * block of a reply's Markdown, as written): no grant is asked. Not for a text a plugin's view
 * gives (`ui-markdown`): that one goes through {@link copyWithGrant}. `null` when it is there,
 * else why not; it never rejects. Call it from the person's press.
 */
export async function copyShown(text: string, clipboard: TextClipboard | undefined): Promise<CopyFailure | null> {
  try {
    if (clipboard === undefined) throw new Error("no clipboard");
    await clipboard.writeText(text);
    return null;
  } catch {
    return clipboardFailed();
  }
}
