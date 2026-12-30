// Whether a key pressed where the focus is counts as typing (wiki: Plugin manifest, "Keys and focus
// scopes"): there only keys with `Mod`, `Ctrl` or `Alt` run a command (keymap.ts's resolveKey), so
// typing never runs one. Read by KeymapHost for every key it is left.

import { typesCharacter } from "./chord";

/** Inputs that take no typing: keys pressed there are not typing either. */
const NOT_TYPED = new Set(["button", "checkbox", "radio", "submit", "reset", "range", "color", "file", "image"]);

/**
 * Marks a region whose read-only text still counts as typing: a diff being resolved, whose read-only
 * side sits beside the side the person types in.
 */
export const TYPING_REGION = "data-key-typing";

/**
 * Whether `press` (a canonical binding; any key when left out) pressed in `el` is typing: in a text
 * field, a select or an editable element. Editable text marked read-only (`aria-readonly="true"`
 * on its editing host, as CodeMirror marks the content of a read-only editor) takes no typing: a
 * character key pressed there types nothing, so it is no typing, and a single-key command of the
 * scope around (the Review screen's v, j, k) still fires while the person selects text in it. Its
 * other keys still are: the arrows, Home, Space and Page Down move or select there, and Enter or
 * Delete must not reach a command (Files' Delete) from it. A read-only text inside
 * `[data-key-typing]` counts as typing whatever the key.
 */
export function isTextField(el: Element | null, press?: string): boolean {
  if (!el) return false;
  if (el instanceof HTMLInputElement) return !NOT_TYPED.has(el.type);
  if (el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) return true;
  if (!(el instanceof HTMLElement) || !el.isContentEditable) return false;
  return press === undefined || !typesCharacter(press) || !readOnlyText(el);
}

/** Whether `el`, editable, is in text that takes no typing (and not in a region that types). */
function readOnlyText(el: HTMLElement): boolean {
  const host = el.closest("[contenteditable]");
  return host?.getAttribute("aria-readonly") === "true" && el.closest(`[${TYPING_REGION}]`) === null;
}
