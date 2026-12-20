// The words of SelectList's sort menu, pager and move announcements, by key, in one place: the
// shell has no i18n layer yet (wiki: UI component guidelines, "What exists"); catalog.ts fills
// them. Nothing is concatenated in a component.

import { fill, pluralForm } from "../../state/catalog";

const EN = {
  "sort.menu": "Sort",
  "sort.button": "Sort: {name}, {direction}",
  // No sort in force. "Manual": the person moves the rows; "default": the order the caller gave.
  "sort.manual": "Manual order",
  "sort.manual.button": "Sort: manual order",
  "sort.default": "Default order",
  "sort.default.button": "Sort: default order",
  "sort.ascending": "Ascending",
  "sort.descending": "Descending",
  "pages": "Pages",
  "page": "Page {page} of {count}",
  "page.previous": "Previous page",
  "page.next": "Next page",
  "move.hint": "Alt+Up or Alt+Down moves the selected items; drag a row to move it.",
  "moved.one": "Moved {count} item to position {position} of {total}",
  "moved.other": "Moved {count} items to position {position} of {total}",
  // A `reorderable` table's or list's row: said once the view has drawn the row at its new place.
  "row.moveHint": "Alt+Up or Alt+Down moves the row; drag a row to move it.",
  "row.moved": "Moved to position {position} of {total}",
} as const;

type ListStringKey = keyof typeof EN;
type Plural<K extends string> = K extends `${infer P}.one` ? P : never;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function lt(key: ListStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** `key`'s sentence for `count`, in the plural form the locale's rules pick. */
export function ltCount(key: Plural<ListStringKey>, count: number, values: Record<string, string | number> = {}): string {
  return lt(`${key}.${pluralForm(count)}`, { ...values, count });
}
