// The compare picker's words (strings.ts spreads them into the Git views' catalogue): the two
// selectors of the Review pane (review.ts, reviewPicker.ts) and the pair in the tab's header.

export const PICKER_EN = {
  "rv.cmp.label": "Compare",
  "rv.cmp.base": "Base",
  "rv.cmp.compare": "Compare",
  "rv.cmp.pair": "{base} ← {compare}",
  "rv.cmp.filterPlaceholder": "Filter conversations, branches…",
  "rv.cmp.kind.conversations": "Conversations",
  "rv.cmp.kind.worktrees": "Worktrees",
  "rv.cmp.kind.branches": "Branches",
  "rv.cmp.kind.pulls": "Pull requests",
  "rv.cmp.group.dirty": "Uncommitted changes",
  "rv.cmp.fills": "fills both sides",
  "rv.cmp.noOwn": "no changes of its own",
  "rv.cmp.dirty.main": "Uncommitted changes (main checkout)",
  "rv.cmp.dirty.tree": "Uncommitted changes · {title}",
  "rv.cmp.conversation": "Conversation: {title}",
  "rv.cmp.uncommitted": "Include uncommitted changes",
  "rv.entry.branch": "Review {branch}…",
  "rv.cmp.guessed": "This conversation does not say what it started from: {base} is used as the base.",
} as const;
