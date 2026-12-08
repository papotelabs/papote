// The words the shell writes around a Markdown text, by key, in one place: the shell has no i18n
// layer yet (wiki: UI component guidelines, "What exists"); catalog.ts fills them.

import { fill } from "../../state/catalog";

const EN = {
  "plain.timeout": "This text took too long to format, so it is shown as plain text.",
  "plain.error": "This text could not be formatted, so it is shown as plain text.",
  "cut": "Shown up to its first {size} KiB.",
  "task.done": "Done",
  "task.open": "Not done",
  "picture": "Image",
  "picture.hidden": "Images are not shown here",
} as const;

type MarkdownStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function mdt(key: MarkdownStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
