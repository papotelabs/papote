// The words the shell writes around a Markdown text, by key, in one place: the shell has no i18n
// layer yet (wiki: UI component guidelines, "What exists"); catalog.ts fills them.

import { fill } from "../../state/catalog";

const EN = {
  "plain.timeout": "This text took too long to format, so it is shown as plain text.",
  "plain.error": "This text could not be formatted, so it is shown as plain text.",
  "cut": "Shown up to its first {size} KiB.",
  "task.done": "Done",
  "task.open": "Not done",
  /** A code block's copy button: its accessible name and tooltip, then what it says once copied. */
  "code.copy": "Copy code",
  "code.copied": "Copied",
  /** The names of a code block and a table, both focusable so the keyboard scrolls them. */
  "code.block": "Code",
  "table": "Table",
  /** An image without alt text. */
  "picture": "Image",
  /** A placeholder's tooltip: an image that is never loaded, one being fetched, one that could not be shown. */
  "picture.hidden": "This image is not loaded",
  "picture.loading": "Loading this image…",
  "picture.failed": "This image could not be loaded",
  /** A web image's placeholder, a button: its accessible name, and its tooltip. */
  "picture.load": "Load the image “{alt}” from {host}",
  "picture.loadUnnamed": "Load an image from {host}",
  /** A web image in a browser tab, drawn as a link: the note after it. */
  "picture.notInBrowser": "(web images are not loaded in the browser)",
  "picture.web": "Not loaded: loading it tells {host} that it is read here. Click to load it.",
  /** A GitHub alert's label (`> [!NOTE]`), by kind. */
  "alert.note": "Note",
  "alert.tip": "Tip",
  "alert.important": "Important",
  "alert.warning": "Warning",
  "alert.caution": "Caution",
  /** The first line of a `<details>` that has no `<summary>`. */
  "details": "Details",
} as const;

type MarkdownStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function mdt(key: MarkdownStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
