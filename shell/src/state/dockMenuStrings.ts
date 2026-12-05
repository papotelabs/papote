// The words of the conversation side's right-click menus (the list's rows, the header, messages,
// command steps, cards, images, the agent chip, tags), by key: the shell has no i18n layer yet
// (wiki: UI component guidelines, "What exists"); catalog.ts fills them. Nothing is concatenated.

import { fill } from "./catalog";

const EN = {
  "copy.link": "Copy link",
  "copy.id": "Copy id",
  "copy.text": "Copy text",
  "copy.markdown": "Copy as Markdown",
  "copy.messageLink": "Copy link to message",
  "copy.command": "Copy command",
  "copy.output": "Copy output",
  "copy.json": "Copy JSON",
  "copy.name": "Copy name",
  "copy.tag": "Copy tag",
  "copy.image": "Copy image",
  "output.show": "Show output",
  "output.hide": "Hide output",
  "image.open": "Open",
  "image.remove": "Remove",
  "new": "New conversation",
  "answered": "Already answered",
  "busy": "Sending…",
  "noText": "No text in this message",
  "question.submit": "Submit",
  "question.dismiss": "Dismiss: {header}",
  "question.undo": "Undo dismiss: {header}",
  "question.dismissMenu": "Dismiss",
  "confirm.confirm": "Confirm",
  "confirm.decline": "Decline…",
  "confirm.once": "Allow once",
  "confirm.always": "Always allow {host}",
  "refused.once": "Allow once",
  "refused.always": "Always allow",
  "refused.keep": "Keep refused",
  "secret.show": "Show",
  "secret.hide": "Hide",
  "secret.copy": "Copy",
  "error.output": "The output could not be read: {message}",
  "error.image": "The image could not be copied: {message}",
  "error.noImageClipboard": "this browser cannot put an image on the clipboard",
  "error.png": "it could not be turned into a PNG",
} as const;

export type DockMenuKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function dmt(key: DockMenuKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
