// The words of the Git plugin's Dashboard panels (Branch, Pull requests, Worktrees), by key, with
// named placeholders, as `views/strings.ts` keeps the tab's: English only until Papote gives
// plugins catalogues; numbers and plurals follow the view's locale. Branch names, titles and the
// backend's messages are data, shown as they are.

import { fillerFor, supported } from "@papote/plugin/view";

const EN = {
  reading: "Reading the repository…",
  readingGithub: "Asking GitHub…",
  problem: "Could not read: {reason}",
  unreadable: "Git's backend answered something this panel cannot read",
  tryAgain: "Try again",
  openGit: "Open Git",
  // Branch
  detached: "detached at {head}",
  unborn: "{branch} · no commits yet",
  noBranch: "no branch",
  noUpstream: "no upstream",
  upToDate: "up to date with {upstream}",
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
  "empty.unreachable": "GitHub could not be reached",
  "empty.failed": "Pull requests not read",
  setToken: "Set the Git token",
  // Worktrees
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
type Plural<K> = K extends `${infer B}.other` ? B : never;
export type PluralKey = Plural<Key>;

const CATALOGUES: Record<string, Record<Key, string>> = { en: EN };

export interface PanelWords {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  plural(key: PluralKey, count: number, vars?: Record<string, string | number>): string;
}

export function panelWords(locale: string): PanelWords {
  const loc = supported(locale);
  const text = CATALOGUES[loc.split("-")[0] ?? "en"] ?? EN;
  const rules = new Intl.PluralRules(loc);
  const fill = fillerFor(loc);
  return {
    locale: loc,
    t: (key, vars) => fill(text[key], vars),
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const s = form in text ? text[form as Key] : text[`${key}.other` as Key];
      return fill(s, { count, ...vars });
    },
  };
}
