// Which menu a right-click opens (contextMenu.ts says the rules): from the element under the
// pointer outwards, the first that answers: a declared menu, a text field or contenteditable
// root's edit menu, a link's. Selected text anywhere in the window adds its Copy group in front.

import { SEPARATOR, providerOf, tidy, type MenuEntry, type MenuFacts } from "./contextMenu";
import { editableMenu, fieldMenu, isEditableRoot, isTextField, linkEntries, selectionEntries } from "./textMenu";

/** What one element along the way answers, or null to ask the next one out. */
export function menuAt(el: Element, facts: MenuFacts): MenuEntry[] | null {
  const provider = providerOf(el);
  if (provider) {
    const entries = tidy(provider(facts) ?? []);
    if (entries.length > 0) return entries;
  }
  // A widget that owns its fields' menu (the terminal's helper textarea) sets `data-menu-owns-fields`.
  if (isTextField(el) && el.closest("[data-menu-owns-fields]") === null) return fieldMenu(el);
  if (isEditableRoot(el)) return editableMenu(el);
  if (el instanceof HTMLAnchorElement && el.hasAttribute("href")) return linkEntries(el);
  return null;
}

/** Whether `el` is in a field or a contenteditable region, where the selection is the field's own. */
function inEditable(el: Element): boolean {
  return (el instanceof HTMLElement && el.isContentEditable) || el.closest("input, textarea") !== null;
}

/** Whether `el` or an ancestor opts out of the selection's own Copy (`data-no-selection-copy`). */
export function noSelectionCopy(el: Pick<Element, "closest">): boolean {
  return el.closest("[data-no-selection-copy]") !== null;
}

function elementOf(node: Node | null): Element | null {
  if (!node) return null;
  return node instanceof Element ? node : node.parentElement;
}

/**
 * The window's selected text, or "": wherever the right-click is, not only on the selection. Empty
 * when the selection lives in a field or contenteditable (their own menu copies it) or under
 * `data-no-selection-copy`: its ends are checked, not the click.
 */
export function selectedText(): string {
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed) return "";
  for (const end of [elementOf(sel.anchorNode), elementOf(sel.focusNode)]) {
    if (end && (inEditable(end) || noSelectionCopy(end))) return "";
  }
  return sel.toString();
}

/** The selection's group, then the menu found: one line between them. */
export function withSelection(selection: readonly MenuEntry[], found: readonly MenuEntry[] | null): MenuEntry[] {
  return tidy([...selection, SEPARATOR, ...(found ?? [])]);
}

/** The menu for a right-click on `target`, or none. */
export function resolveMenu(target: Element, via: MenuFacts["via"], at: MenuFacts["at"]): MenuEntry[] {
  const selection = selectedText();
  const facts: MenuFacts = { target, via, at, selection };
  let found: MenuEntry[] | null = null;
  for (let el: Element | null = target; el && found === null; el = el.parentElement) found = menuAt(el, facts);
  if (selection === "") return found ?? [];
  return withSelection(selectionEntries(selection, target.closest("[data-select-scope]")), found);
}
