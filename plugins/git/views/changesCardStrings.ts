// The words of the card `git.show_changes` leaves in the conversation (views/changesCard.ts);
// strings.ts spreads them into the Git views' catalogue. The count of files and of lines are the
// Review's own (`rv.files`, `rv.plus`, `rv.minus`).

export const CARD_EN = {
  "card.where.main": "Main checkout",
  "card.where.tree": "Worktree of the conversation “{title}”",
  "card.where.slug": "Worktree {slug}",
  "card.what.uncommitted": "Uncommitted changes",
  "card.what.branchDirty": "{head} with its uncommitted changes, compared with {base}",
  "card.what.branch": "{head} compared with {base}",
  "card.what.commit": "Commit {short}",
  "card.what.commitSubject": "Commit {short}: {subject}",
  "card.cut": "These counts are a minimum: Git could not list every changed file.",
  "card.uncounted.one": "These counts are a minimum: the lines of {count} untracked file were not counted (too large, or unreadable).",
  "card.uncounted.other": "These counts are a minimum: the lines of {count} untracked files were not counted (too large, or unreadable).",
  "card.path": "Opens on {path}",
  "card.open": "See diff",
  "card.unreadable": "This card could not be read: ask for the changes to be shown again.",
} as const;
