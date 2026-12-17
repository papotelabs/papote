// The words of the shell's default right-click menus (editable text, selected text, links) and
// of their failures, by key: the shell has no i18n layer yet (wiki: UI component guidelines,
// "How the shell does it"); catalog.ts fills them. Nothing is concatenated in a component.

import { fill } from "../../state/catalog";

const EN = {
  "menu.label": "Actions",
  "edit.label": "Edit",
  "edit.undo": "Undo",
  "edit.redo": "Redo",
  "edit.cut": "Cut",
  "edit.copy": "Copy",
  "edit.paste": "Paste",
  "edit.selectAll": "Select all",
  "spell.add": "Add to dictionary",
  "spell.none": "No suggestions",
  "link.label": "Link",
  "link.open": "Open link",
  "link.copy": "Copy link",
  "error.from": "Papote",
  "error.copy": "Could not copy to the clipboard: {reason}",
  "error.paste": "Could not read the clipboard: {reason}",
} as const;

export type MenuStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function mt(key: MenuStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
