// What a view asks the shell to do outside its worker, only on the person's press (wiki: Remote
// rendering, "Leaving the view: an address, the clipboard"): open an `https:` address in the
// system's browser, and put text on the clipboard. Shared by the SDK, which checks before it
// sends, and the shell, which checks again (a worker is untrusted).
//
// - A `ui-menu-item`'s `open` or `copyText`, and a toast action's `open`: the shell acts in the
//   person's own press of the item or the button, so no gesture window is needed.
// - The calls `openExternal(url)` and `copyText(text)` of `@papote/plugin/view`, made from an
//   event handler: the shell honours them only within GESTURE_MS of a press or key of the
//   person's that reached this view as an event (or a toast action), and rejects otherwise.

/** How long after the person's press, told to the view, it may still open an address or copy (as `ui-capture`'s). */
export const ACT_GESTURE_MS = 1000;

/** The host grant (`capability:clipboard.write`) a view needs to write the clipboard. */
export const CLIPBOARD_GRANT = "clipboard.write";

/**
 * The most a `copyText` may carry: its text's length as JSON in UTF-8 bytes (a quote, a backslash,
 * a newline count 2). Under the 1,000,000-byte cap of a worker's message, with room for the rest of
 * the message, so a text that fits never gets the view stopped.
 */
export const COPY_TEXT_MAX_BYTES = 999_000;

/** Why `openExternal` was refused (`CallError.code`). */
export type OpenExternalErrorCode =
  /** Not a well-formed `https:` address without user or password. */
  | "not-https"
  /** Not within the person's press (or one press already opened an address). */
  | "no-gesture"
  /** The system browser could not be reached. */
  | "open-failed";

/** Why `copyText` was refused (`CallError.code`). */
export type CopyTextErrorCode =
  /** The plugin's grant lacks `capability:clipboard.write`. */
  | "not-granted"
  /** Not within the person's press. */
  | "no-gesture"
  /** Over {@link COPY_TEXT_MAX_BYTES}, or not a string. */
  | "too-large"
  /** The system refused the write. */
  | "clipboard-failed";

/** The view asks the shell to open `url` in the system's browser; answered by a `result` of `id`. */
export interface OpenExternalMessage {
  t: "open-external";
  id: number;
  url: string;
}

/** The view asks the shell to put `text` on the clipboard; answered by a `result` of `id`. */
export interface CopyTextMessage {
  t: "copy-text";
  id: number;
  text: string;
}

/** The longest address a view may ask to open (the shell's limit for a link a plugin gives). */
export const HREF_MAX = 2048;

/**
 * `url` as the address it opens, when it is a well-formed `https:` address without user or
 * password; else null. What a `ui-link` opens outside Papote, and nothing else.
 */
export function httpsHref(url: unknown): string | null {
  if (typeof url !== "string" || url.length > HREF_MAX) return null;
  let parsed: URL;
  try {
    parsed = new URL(url.trim());
  } catch {
    return null;
  }
  if (parsed.protocol !== "https:" || parsed.hostname === "" || parsed.username !== "" || parsed.password !== "") return null;
  return parsed.href;
}

/** The host an `https:` address goes to (`github.com`), shown beside an item that opens it; null when it is not one. */
export function hrefHost(url: unknown): string | null {
  const href = httpsHref(url);
  return href === null ? null : new URL(href).host;
}

/** A text's size as a `copy-text` carries it: its JSON in UTF-8 bytes. */
export function copyTextBytes(text: string): number {
  return new TextEncoder().encode(JSON.stringify(text)).length;
}
