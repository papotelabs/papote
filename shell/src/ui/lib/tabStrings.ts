// The words of a tab strip (Tabs.tsx, TabRename.tsx), by key, in one place: the shell has no i18n
// layer yet (wiki: UI component guidelines, "What exists"); catalog.ts fills them. Nothing is
// concatenated in a component.

import type { TabMark } from "@papote/plugin";
import { fill } from "../../state/catalog";

const EN = {
  "close": "Close {label}",
  "more": "More actions for {label}",
  "rename": "Rename {label}",
  "readOnly": "read only,",
  "notSaved": ", not saved",
  "notSavedTitle": "{label} · not saved",
  "marked": ", {mark}",
  "markedTitle": "{title}, {mark}",
} as const;

type TabStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function tabText(key: TabStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** A tab's tooltip: its whole label, `not saved`, and its mark's label. */
export function tabTitle(tab: { label: string; dot?: boolean | undefined; mark?: TabMark | undefined }): string {
  const title = tab.dot === true ? tabText("notSavedTitle", { label: tab.label }) : tab.label;
  return tab.mark ? tabText("markedTitle", { title, mark: tab.mark.label }) : title;
}
