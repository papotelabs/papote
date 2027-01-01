// A filter field's list: the first list after the field in the field's own group, where ArrowDown
// in a `search` field moves the focus (RemoteTextField.tsx; the plugin contract's `ui-text-field`),
// as a filter over its list does (Git's branch switcher: "Filter branches" over the branches). The
// group is the stack the field stands in (a row with it, as Git's Review filter and its options
// button, counts as the field's place in that stack), else its popover or dialog: a list of
// another stack of the view, unrelated, is never reached. The list's own tab stop takes the focus
// (a list box's current option, a virtual list's box), so its keys go on from there.

const LISTS = '[role="listbox"], [role="tree"], [role="grid"], [role="treegrid"]';
/** The field's group: the stack it stands in, else its overlay or dialog. */
const GROUP = '.ui-stack, [data-overlay], dialog, [role="dialog"]';

/** The element of the first list after `field` in its group that takes the focus; null when none. */
export function listAfter(field: HTMLElement): HTMLElement | null {
  const group = field.closest(GROUP);
  if (group === null) return null;
  for (const list of group.querySelectorAll<HTMLElement>(LISTS)) {
    if ((field.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING) === 0) continue;
    if (list.getAttribute("tabindex") === "0") return list;
    const stop = list.querySelector<HTMLElement>('[tabindex="0"]');
    if (stop !== null) return stop;
  }
  return null;
}
