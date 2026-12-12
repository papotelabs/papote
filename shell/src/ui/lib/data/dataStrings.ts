// The words the data-display components (DataDisplay.tsx) write around a view's data, by key: the
// shell has no i18n layer yet (wiki: UI component guidelines, "How the shell does it"); catalog.ts
// fills them. Nothing is concatenated in a component.

import type { Severity } from "@papote/plugin";
import { fill } from "../../../state/catalog";

const EN = {
  "severity.error": "Error",
  "severity.warning": "Warning",
  "severity.info": "Information",
  "severity.hint": "Hint",
  /** A findings group's count of one severity, as its title. */
  "count": "{severity}: {count}",
  "location.line": "{path}:{line}",
  "location.column": "{path}:{line}:{column}",
} as const;

export type DataStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function dt(key: DataStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** The word of a severity, for the screen reader and a count's title. */
export function severityWord(severity: Severity): string {
  return dt(`severity.${severity}`);
}
