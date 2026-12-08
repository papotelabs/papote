// The words of the Git family: the shell's own, for what a view did not name. A per-area
// catalogue (ui-component-guidelines, rule 1), so a language is added in one place; catalog.ts
// fills the placeholders and picks the plural form.

import { fill, pluralForm } from "../../../state/catalog";

const CUT = { one: "{count} more line not shown.", other: "{count} more lines not shown." } as const;

export const GIT_WORDS = {
  /** A commit list with no commit and no `empty` text. */
  noCommits: "No commits.",
  /** A blame run not committed yet. */
  uncommitted: "Not committed yet",
  /** The blame's last line when `cut` lines were not drawn. */
  blameCut: (cut: number): string => fill(CUT[pluralForm(cut)], { count: cut }),
  /** The conflict buttons, when the view gave none. */
  useOurs: "Use ours",
  useTheirs: "Use theirs",
  useBoth: "Use both",
  /** The columns' headings when the markers name no side. */
  ours: "Ours",
  theirs: "Theirs",
  base: "Base",
  /** Undoes a choice. */
  undo: "Undo",
  /** A conflict's heading: its place among them. */
  conflictOf: (n: number, total: number): string => fill("Conflict {n} of {total}", { n, total }),
  /** The summary line of a conflict view. */
  summary: (resolved: number, total: number): string => (total === 0 ? "No conflicts." : fill("{resolved} of {total} conflicts resolved", { resolved, total })),
  /** A commit's accessible name in the list: hash, subject. */
  commit: (hash: string, subject: string): string => fill("{hash} {subject}", { hash, subject }),
} as const;
