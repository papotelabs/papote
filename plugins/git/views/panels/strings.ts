// The words of the Git plugin's Dashboard panels (Branch, Pull requests, Worktrees), by key, with
// named placeholders, as `views/strings.ts` keeps the tab's: English only until Papote gives
// plugins catalogues; numbers and plurals follow the view's locale. Branch names, titles and the
// backend's messages are data, shown as they are.

import { catalogue, type PluralBase, type Words } from "@papote/plugin/view";

const EN = {
  reading: "Reading the repository…",
  readingGithub: "Asking GitHub…",
  // A read that failed: a toast with why, and what the panel says is missing (panel.ts).
  problem: "{what}: {reason}",
  "missing.branch": "Branch not loaded",
  "missing.pulls": "Pull requests not loaded",
  "missing.worktrees": "Worktrees not loaded",
  // An answer that says why there is nothing to show (no repository, git not installed): the
  // empty state's title, over the backend's sentence, as "empty.failed" is for Pull requests.
  "unread.branch": "Branch not read",
  "unread.worktrees": "Worktrees not read",
  unreadable: "Git's backend answered something this panel cannot read",
  retry: "Retry",
  openGit: "Open Git",
  // Branch: each line stands alone, so it starts with a capital; what follows a "·" stays lowercase.
  detached: "Detached at {head}",
  unborn: "{branch} · no commits yet",
  noBranch: "No branch",
  noUpstream: "Not published",
  upToDate: "Up to date with {upstream}",
  aheadBehind: "{counts} {upstream}",
  ahead: "↑{count}",
  behind: "↓{count}",
  "staged.one": "{count} staged",
  "staged.other": "{count} staged",
  "unstaged.one": "{count} unstaged",
  "unstaged.other": "{count} unstaged",
  "untracked.one": "{count} untracked",
  "untracked.other": "{count} untracked",
  "conflicts.one": "{count} conflict",
  "conflicts.other": "{count} conflicts",
  clean: "No changes",
  moreFiles: "more files than Git could count",
  commitsLabel: "Last commits",
  noCommits: "No commits yet",
  operation: "A {operation} is in progress",
  // Pull requests
  pullsLabel: "Open pull requests of {repository}",
  pullsMore: "{shown} of {total} open",
  draft: "draft",
  by: "#{number} · {author}",
  "checks.passing": "Checks passing",
  "checks.failing": "Checks failing",
  "checks.pending": "Checks running",
  "checks.none": "No checks",
  "checks.unknown": "Checks unknown",
  "threads.one": "{count} unresolved thread",
  "threads.other": "{count} unresolved threads",
  threadsFloor: "{count}+ unresolved threads",
  "empty.none": "No open pull requests",
  "empty.noneText": "{repository} has no open pull request.",
  "empty.no-github": "No GitHub remote",
  "empty.no-token": "No Git token",
  "empty.credentials": "GitHub refused the Git token",
  "empty.not-found": "Repository not found on GitHub",
  "empty.failed": "Pull requests not read",
  setToken: "Set the Git token",
  // Worktrees: the states are badges, lowercase as the pull requests' draft and threads badges.
  worktreesLabel: "Conversations' worktrees",
  noWorktrees: "No worktrees",
  noWorktreesText: "A conversation with its own working folder gets a worktree here.",
  "changed.one": "{count} uncommitted",
  "changed.other": "{count} uncommitted",
  cleanTree: "clean",
  gone: "gone",
  unknownChanges: "changes not read",
  openConversation: "Open the conversation",
  worktreesMore: "{shown} of {total} (the setting Worktrees listed)",
} as const;

export type Key = keyof typeof EN;
export type PluralKey = PluralBase<Key>;
export type PanelWords = Words<Key>;

/** The panels' words in `locale`. */
export const panelWords: (locale: string) => PanelWords = catalogue<Key>(EN);
