// The Git views' words, by key, with named placeholders, and the locale's formats (wiki: UI
// component guidelines › Text: i18n). English only until Papote gives plugins catalogues: a locale
// without its own falls back to `en`; numbers and plurals follow the view's locale. Paths, branch
// names and the backend's messages are data, shown as they are.

const EN = {
  changes: "Changes",
  loading: "Reading the repository…",
  loadFailed: "Could not read the repository: {reason}",
  answerUnreadable: "Git's backend answered something this view cannot read",
  refresh: "Refresh",
  refreshLabel: "Read the repository again",
  tryAgain: "Try again",
  "group.conflict": "Conflicts",
  "group.staged": "Staged",
  "group.unstaged": "Changes",
  "group.untracked": "Untracked",
  nothingChanged: "Nothing to commit: the working folder matches the last commit.",
  branch: "{branch}",
  detached: "detached at {head}",
  unborn: "{branch} · no commits yet",
  noBranch: "no branch",
  ahead: "↑{count}",
  behind: "↓{count}",
  operation: "A {operation} is in progress: finish it or abort it in a terminal.",
  "files.one": "{count} changed file",
  "files.other": "{count} changed files",
  listedOf: "{listed} of {total} files listed (the setting Files listed in Changes). A folder that should be ignored, such as node_modules or target, belongs in .gitignore.",
  moreThan: "More files than git's answer could hold: only the first are counted.",
  filterLabel: "Filter the files",
  filterPlaceholder: "Filter by path",
  noMatch: "No changed file matches “{filter}”.",
  matchedOf: "{matched} of {total} files match.",
  binary: "binary",
  submodule: "submodule",
  renamedFrom: "from {from}",
  added: "+{count}",
  removed: "−{count}",
  letterLabel: "{letter}: {meaning}",
  "letter.M": "modified",
  "letter.A": "added",
  "letter.D": "deleted",
  "letter.R": "renamed",
  "letter.C": "copied",
  "letter.T": "type changed",
  "letter.?": "untracked",
  "letter.U": "conflict",
  overviewTitle: "Git",
  overviewHint: "Choose a file in Changes to see its diff.",
  overviewClean: "No changes. The diff of a file shows here once you change one.",
  readOnlyNote: "Read-only in this version: stage, commit and discard come later.",
  "state.not-repository": "This folder is not a Git repository",
  "state.outside": "The repository is outside this workspace's folder",
  "state.bare": "Git cannot read this repository",
  "state.git-missing": "git was not found",
  "state.timeout": "git took too long",
  "state.failed": "Git could not read the repository",
  "hint.not-repository": "Papote works there, but without the Changes view. Run git init in a terminal there to make a repository, then Refresh.",
  "hint.outside": "Git's permission covers the workspace's folder only. Point the workspace at the repository's top.",
  "hint.bare": "Only a repository with a working folder can be read.",
  "hint.git-missing": "Install git 2.38 or newer, then use Detect again in Git's permissions (Settings › Marketplace › Git).",
  "hint.timeout": "Try again; a repository this large may need the setting Time a read may take raised.",
  "hint.failed": "",
  layout: "Layout",
  unified: "Unified",
  split: "Split",
  whitespace: "Whitespace",
  "ws.all": "Show all",
  "ws.ignore-change": "Ignore changes in whitespace",
  "ws.ignore-all": "Ignore all whitespace",
  "ws.ignore-cr-at-eol": "Ignore a CR at the end of a line",
  "side.conflict": "Conflict",
  "side.staged": "Staged",
  "side.unstaged": "Not staged",
  "side.untracked": "Untracked",
  sideLabel: "Which change",
  "label.head": "HEAD",
  "label.index": "Index",
  "label.worktree": "Working folder",
  "label.empty": "Nothing",
  openInEditor: "Open in editor",
  backToOverview: "Overview",
  noSuchChange: "{path} has no change now.",
  fileFailed: "Could not read the diff of {path}: {reason}",
  binaryFile: "{path} is a binary file: no text diff.",
  submoduleFile: "{path} is a submodule: its commit changed, its files are not compared here.",
  tooLarge: "{path} is larger than {limit} KB (the setting Largest diff shown).",
  loadDiff: "Load the diff",
  noChangeWs: "Only whitespace changed in {path}: nothing is left once whitespace is ignored ({option}).",
  showAll: "Show all",
  wsNote: "The diff below shows whitespace as it is; the counts ignore it ({option}).",
  // The branch switcher (views/branch.ts).
  "br.switch": "Switch branch",
  "br.loading": "Branch…",
  "br.noRepo": "No repository",
  "br.unreadable": "Branch unknown",
  "br.detached": "detached",
  "br.ahead": "↑{count}",
  "br.behind": "↓{count}",
  "br.tip.tracks": "tracks {upstream}",
  "br.tip.level": "level with {upstream}",
  "br.tip.ahead": "{count} ahead",
  "br.tip.behind": "{count} behind",
  "br.tip.noUpstream": "no upstream",
  "br.tip.gone": "its upstream {upstream} is gone",
  "br.tip.detached": "Detached HEAD at {head}",
  "br.tip.unborn": "no commits yet",
  "br.tip.dirty": "uncommitted changes",
  "br.op.rebase": "rebasing",
  "br.op.rebaseStep": "rebasing {step}/{total}",
  "br.op.merge": "merging",
  "br.op.cherry-pick": "cherry-picking",
  "br.op.revert": "reverting",
  "br.op.bisect": "bisecting",
  "br.busy.title": "A {operation} is in progress on {branch}",
  "br.busy.rebase": "Rebasing {branch}",
  "br.busy.rebaseOnto": "Rebasing {branch} onto {onto}",
  "br.busy.steps": "{step} of {total} commits applied.",
  "br.busy.text": "Switching and creating branches are off until it is continued or aborted, in a terminal: git {operation} --continue, or --abort.",
  "br.busy.open": "Open Git › Changes",
  filterBranches: "Filter branches",
  "br.local": "Local branches",
  "br.remote": "Remote branches",
  "br.remoteNote": "without a local one",
  "br.count": "{count}",
  "br.shown": "{shown} of {total}",
  "br.noMatch": "No branch matches “{filter}”.",
  "br.none": "No local branch yet.",
  "br.noUpstream": "no upstream",
  "br.upstreamGone": "{upstream}, gone",
  "br.inConversation": "in the worktree of the conversation “{name}”",
  "br.inWorktree": "checked out in {path}",
  "br.newLocal": "new local {name}, tracking it",
  "br.listLabel": "Branches: choose a local one to switch to it, a remote one to check it out as a new local branch",
  "br.escKey": "Esc",
  "br.create": "Create branch from here…",
  "br.createFrom": "{branch} at {head}",
  "br.createTitle": "New branch, from {from}",
  "br.createName": "New branch name",
  "br.createHint": "Switches to it. Uncommitted changes stay as they are and come along.",
  "br.cancel": "Cancel",
  "br.createGo": "Create and switch",
  fetch: "Fetch",
  "br.fetching": "Fetching {remote}…",
  "br.fetchNever": "{remote} · not fetched yet",
  "br.fetchWhen": "{remote} · {when}",
  "br.noRemote": "no remote",
  "br.justNow": "just now",
  "br.fetched": "✓ Fetched {remote} just now: {what}",
  "br.fetchedNothing": "nothing new",
  "br.fetched.new.one": "{count} new branch",
  "br.fetched.new.other": "{count} new branches",
  "br.fetched.updated.one": "{count} branch moved",
  "br.fetched.updated.other": "{count} branches moved",
  "br.fetched.gone.one": "{count} branch gone",
  "br.fetched.gone.other": "{count} branches gone",
  "br.fetched.behind": "{branch} ↓{count}",
  "br.working": "Working…",
  "br.dismiss": "Dismiss",
  "br.openChanges": "Open them in Git › Changes",
  "br.refused.switch": "Can't switch to {branch}",
  "br.refused.create": "Can't create {branch}",
  "br.refused.track": "Can't check out {branch}",
  "br.refused.fetch": "Can't fetch {remote}",
  "br.overwrite": "It would overwrite uncommitted changes:",
  "br.overwriteEnd": "Commit or discard them first. Papote does not stash them for you.",
  "br.moreFiles": "and {count} more",
  "br.untracked": "{path} (untracked)",
  "br.why.operation": "An operation is in progress: finish it or abort it first.",
  "br.why.elsewhere": "It is checked out in another worktree: a branch is checked out in one place at a time.",
  "br.why.exists": "A branch of that name exists already.",
  "br.why.existsTracking": "A local branch of that name exists already, tracking it: switch to it in Local branches.",
  "br.why.not-found": "It is not there any more: Fetch, then try again.",
  "br.why.invalid-name": String.raw`That is not a valid branch name: no spaces, no ~ ^ : ? * [ \, no .. and no leading -.`,
  "br.why.conflicts": "The index has conflicts: resolve them first.",
  "br.why.locked": "Another git is writing in this repository: try again once it ends.",
  "br.why.no-remote": "This repository has no remote to fetch.",
  "br.why.credentials": "This remote asks you to sign in. Signing in to a remote comes in a later version of Git; fetch it in a terminal for now.",
  "br.why.ssh": "This remote is reached over SSH, which Git does not support yet: fetch it in a terminal.",
  "br.why.host-not-granted": "This remote's host is not in Git's network permission: only github.com, local folders and the hosts you grant are reached.",
  "br.why.unreachable": "The remote could not be reached: check the network and the remote's address.",
  "br.why.timeout": "git took too long: try again.",
  "br.why.git-missing": "git was not found: install git 2.38 or newer.",
  "br.why.failed": "git refused:",
  "br.warning": "Switched to {branch}. git says: {warning}",
} as const;

export type Key = keyof typeof EN;
type Plural<K> = K extends `${infer B}.other` ? B : never;
export type PluralKey = Plural<Key>;

const CATALOGUES: Record<string, Record<Key, string>> = { en: EN };

export interface Words {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  plural(key: PluralKey, count: number, vars?: Record<string, string | number>): string;
  /** The words of a key built from data (`state.<kind>`), or `fallback` when there is none. */
  maybe(key: string, fallback: string, vars?: Record<string, string | number>): string;
}

export function words(locale: string): Words {
  const loc = supported(locale);
  const text = CATALOGUES[loc.split("-")[0] ?? "en"] ?? EN;
  const number = new Intl.NumberFormat(loc);
  const rules = new Intl.PluralRules(loc);
  const fill = (s: string, vars: Record<string, string | number> = {}): string =>
    s.replace(/\{(\w+)\}/g, (all, name: string) => {
      const v = Object.hasOwn(vars, name) ? vars[name] : undefined;
      if (v === undefined) return all;
      return typeof v === "number" ? number.format(v) : v;
    });
  return {
    locale: loc,
    t: (key, vars) => fill(text[key], vars),
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const s = form in text ? text[form as Key] : text[`${key}.other` as Key];
      return fill(s, { count, ...vars });
    },
    maybe: (key, fallback, vars) => (Object.hasOwn(text, key) ? fill(text[key as Key], vars) : fallback),
  };
}

function supported(locale: string): string {
  try {
    return Intl.NumberFormat.supportedLocalesOf([locale]).length > 0 ? locale : "en";
  } catch {
    return "en";
  }
}
