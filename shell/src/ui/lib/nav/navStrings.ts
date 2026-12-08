// The words of the navigation family (Toolbar, Breadcrumb, SplitButton, Picker), for what a view
// did not name, by key: the shell has no i18n layer yet (wiki: UI component guidelines, "How the
// shell does it"); catalog.ts fills them. Nothing is concatenated in a component.

import { catalogue } from "../../../state/catalog";

const EN = {
  /** The overflow button of a toolbar, the folded steps of a breadcrumb. */
  "more": "More",
  /** A split button's caret and its menu. */
  "moreActions": "More actions",
  /** A picker's filter field. */
  "filter": "Filter",
  /** A picker's accessible name: what it picks, then what is picked. */
  "picker.name": "{label}: {value}",
} as const;

export const navWords = catalogue<keyof typeof EN>(EN);
