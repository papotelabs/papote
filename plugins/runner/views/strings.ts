// The Runner tab's words, by key with named placeholders, and the locale's numbers, times and
// durations (wiki: UI component guidelines › 1. Text: i18n). English only until Papote gives
// plugins catalogues: a locale without its own falls back to `en`, while numbers and dates follow
// the view's locale all the same. The pattern is the Terminal's `views/strings.ts`.

import { catalogue, formats, supported, type PluralBase } from "@papote/plugin/view";

const EN = {
  title: "Runner",
  scripts: "Scripts",
  scriptList: "Scripts of this workspace",
  newScript: "New script",
  keptIn: "Kept in {path}, shared through git.",
  reading: "Reading the scripts…",
  splitter: "Resize the list of scripts",
  back: "All scripts",
  tryAgain: "Try again",
  dismiss: "Close this message",

  "state.running": "running",
  "state.stopping": "stopping",
  "state.succeeded": "succeeded",
  "state.failed": "failed",
  "state.stopped": "stopped",
  "state.never": "never run",
  "state.needsOk": "Needs your OK",
  "state.invalid": "cannot run",
  "row.ended": "{state} {when}",

  start: "Start",
  stop: "Stop",
  restart: "Restart",
  edit: "Edit",
  delete: "Delete",
  "edit.named": "Edit {name}",
  "delete.named": "Delete {name}",
  "actions.named": "Actions of {name}",
  "actions.list": "Script list actions",
  "actions.many": "Actions of the selected scripts",
  "actions.form": "Script form actions",
  moreActions: "More actions",

  "meta.folder": "Folder {folder}",
  "meta.workspace": "the workspace",
  "meta.run": "run {id}",
  "meta.pid": "pid {pid}",
  "meta.runningFor": "running for",
  "meta.took": "took {duration}",
  "meta.exit": "exit {code}",
  "meta.byYou": "started by you, {when}",
  "meta.byAgent": "started by an agent, {when}",
  "meta.byAgentTitled": "started by an agent ({title}), {when}",
  "meta.notWritten": "not written in this tab: a git pull, a hand edit or an agent",
  "meta.savedByAgent": "saved by an agent",
  "meta.savedByAgentTitled": "saved by an agent: {title}",
  "meta.savedWhen": "{who}, {when}",
  "meta.changed": "changed in {path} since you last wrote or allowed it",
  "meta.worktree": "Runs in the agent's worktree when an agent in one starts it",

  "worktree.title": "In agents' worktrees",
  "worktree.flag": "worktree",
  "worktree.mark": "worktree {folder}",
  "worktree.started": "{state} · {by}",
  "worktree.log": "Log",
  "worktree.logOf": "Log of the run in {folder}",
  "worktree.stop": "Stop",
  "worktree.stopOf": "Stop the run in {folder}",

  "views.label": "Script views",
  "views.run": "Run",
  "views.history": "History",
  "run.neverTitle": "Not run yet",
  "run.neverText": "Start runs {line} in {folder}. What it prints shows here as it runs.",
  "log.label": "Log of {name}, run {id}",
  "log.labelPast": "Log of {name}, run {id}, past run",
  "log.waiting": "Waiting for output…",
  "log.reading": "Reading the stored log…",
  "log.endedCode": "{state} · exit code {code} · {time}",
  "log.ended": "{state} · {time}",
  "log.endedOnRestart": "ended when Papote restarted · {time}",
  "log.stoppedByWorktreeEnd": "Stopped: worktree ended · {time}",
  "log.skipped": "The first {size} of this log are not shown here.",
  "log.removed": "This run's stored log was removed: by its age, the space logs may take, or Delete log.",
  "log.problem": "The log could not be read: {reason}",
  "log.refused": "The log refused output: {message}",
  "log.badAnswer": "the backend's answer was not a log read",
  "failure.title": "{name} failed: exit code {code}",
  "failure.titleNoCode": "{name} failed",
  "failure.when": "At {time}, after {duration}.",
  "failure.lines": "The last error lines",
  "failure.linesProblem": "The last error lines could not be read: {reason}. Trying again.",
  "failure.find": "Find this line in the log",
  "hist.label": "Past runs of {name}",
  "hist.run": "Run",
  "hist.started": "Started",
  "hist.took": "Took",
  "hist.exit": "Exit",
  "hist.by": "Started by",
  "hist.log": "Log",
  "hist.stateCode": "{state} · {code}",
  "hist.endedOnRestart": "ended when Papote restarted",
  "hist.stoppedByWorktreeEnd": "Stopped: worktree ended",
  "hist.byYou": "you",
  "hist.byAgent": "an agent",
  "hist.byAgentTitled": "an agent: {title}",
  "hist.live": "live, in Run",
  "hist.liveLog": "live · open",
  "hist.liveOpen": "live · open below",
  "hist.liveHead": "{id} · live",
  "hist.logRemoved": "log removed",
  "hist.open": "{size} · open",
  "hist.reading": "Reading the past runs…",
  "hist.problem": "The past runs could not be read: {reason}",
  "hist.emptyTitle": "No past runs yet",
  "hist.emptyText": "Each run of {name} is kept here with what it printed, once it has started.",
  "hist.stored": "{id} · stored log",
  "hist.deleteLog": "Delete log",
  "hist.deleteTitle": "Delete the log of run {id}?",
  "hist.deleteText": "What the run printed is removed from Papote's data; the run stays in History, marked log removed. This cannot be undone.",
  "hist.deleteFailed": "The log was not deleted: {reason}",
  "runsProblem": "The runs could not be read: {reason}",

  "panel.open": "Open Runner",
  "panel.runs": "Runs",
  "panel.byYou": "started by you",
  "panel.live": "{state} · {by}",
  "panel.endedCode": "{state} {when} · exit code {code}",
  "panel.endedOnRestart": "ended {when}, when Papote restarted",
  "panel.stoppedByWorktreeEnd": "Stopped {when}: worktree ended",
  "panel.reading": "Reading the runs…",
  "panel.emptyTitle": "No runs yet",
  "panel.emptyText": "Start a script in the Runner tab: it shows here while it runs, and after it ends.",
  "panel.problem": "The runs could not be read: {reason}",
  "panel.badAnswer": "the Runner's answer was not a list of runs.",

  "ok.newTitle": "{name} needs your OK before it can run",
  "ok.newText": "It was not written in this tab: a git pull, a hand edit or an agent wrote it. Nothing runs until you allow it: not from here, the Dashboard or an agent.",
  "ok.changedTitle": "{name} changed: it needs your OK again",
  "ok.changedText": "Its line in {path} is not the one you last wrote or allowed: someone else changed it (a git pull, a hand edit or an agent). Its past runs stay in History.",
  "ok.agentTextTitled": "An agent wrote it with save_script in the conversation {title}. Nothing runs until you allow it: not from here, the Dashboard or an agent.",
  "ok.agentText": "An agent wrote it with save_script. Nothing runs until you allow it: not from here, the Dashboard or an agent.",
  "ok.command": "Command",
  "ok.commandNote": "The program, then each argument in a box of its own, run as written with no shell. A hidden character is written out as ⟨U+…⟩.",
  "ok.emptyWord": "(an empty argument)",
  "ok.folder": "Folder",
  "ok.env": "Environment",
  "ok.envNote": "Added to yours.",
  "ok.worktree": "Worktree",
  "ok.worktreeOn": "Runs in the agent's worktree",
  "ok.worktreeNote": "An agent working in a folder of its own inside the workspace runs it there, Folder taken inside it. Allowing it covers every such folder.",
  "ok.none": "none",
  "ok.diff": "Old and new lines",
  "ok.change": "Change",
  "ok.field": "Field",
  "ok.value": "Value",
  "ok.removed": "−",
  "ok.added": "+",
  "ok.notCovered": "What Allow does not cover: what {command} does is written in the project's files (a package.json, a script), which a git pull can change. Allowing this is the same trust as typing the command yourself.",
  allow: "Allow",
  editFirst: "Edit first",
  "ok.allowed": "Allowed by you. {name} can start now, from here, the Dashboard or an agent. If its line changes again, it needs your OK again.",

  "invalid.title": "{name} cannot run as written",
  "invalid.text": "{problem}",
  "invalid.unnamed": "A script with no usable name",
  "invalid.fix": "Edit it here to write it again, or fix {path} by hand.",

  "form.new": "New script",
  "form.edit": "Edit {name}",
  "form.note": "Saved into {path}, which is committed: never put a secret in it. What you save here can start at once.",
  "form.running": "{name} is running: the change applies from its next start. Restart it after saving.",
  "form.name": "Name",
  "form.nameHint": "Unique, at most 60 characters. Agents and links start it by this name.",
  "form.command": "Command",
  "form.commandHint": "No shell: &&, |, > and $VAR are plain text. For a pipeline, run a script: node scripts/x.mjs",
  "form.folder": "Folder",
  "form.folderHint": "Relative to the workspace; empty for the workspace itself. No ..",
  "form.worktree": "Runs in the agent's worktree",
  "form.worktreeHint": "An agent working in a folder of its own (a Git worktree) runs it there, as a run of its own, Folder taken inside it. Started here, it runs in the workspace.",
  "form.env": "Environment",
  "form.envName": "Variable name",
  "form.envValue": "Value",
  "form.envRemove": "Remove {name}",
  "form.envRemoveUnnamed": "Remove this variable",
  "form.envAdd": "Add a variable",
  "form.envHint": "Added to yours. Never a secret: the file is committed. Names starting PAPOTE_ are refused.",
  "form.envDuplicate": "The variable {name} is written twice.",
  "form.envNoName": "A variable has a value but no name.",
  cancel: "Cancel",
  save: "Save",
  saving: "Saving…",
  "saved.running": "Saved. {name} is still running the command it started with: restart it for the change to apply.",

  "delete.title": "Delete {name}?",
  "delete.text": "Removes {name} from {path}. The file is shared through git, so it goes for everyone who pulls.",
  "delete.running": "It is running: Delete stops it first. Its past runs and their stored logs go with it.",
  "delete.idle": "Its past runs and their stored logs go with it.",
  "delete.confirmRunning": "Stop and delete",
  "delete.confirm": "Delete",

  "empty.title": "No scripts yet",
  "empty.text": "A script is a command you would type, in a folder of the workspace, with some environment. They are kept in {path} and shared through git.",
  "noFolder.title": "This workspace has no folder",
  "noFolder.text": "The Runner runs commands in a workspace's folder and keeps its scripts there. Give this workspace a folder to use it.",
  "noFolder.choose": "Choose a folder…",
  "unreadable.title": "The scripts cannot be read",
  "unreadable.text": "{path} cannot be read: {problem}. Nothing is written over it until it is fixed.",
  "unreadable.open": "Open it in Files",
  "failed.title": "The scripts could not be read",
  "failed.text": "{reason}",
  "failed.reload": "The scripts could not be read again: {reason}",

  "address.noScript": "There is no script named {name}.",
  "address.noRun": "There is no run {id}: it may have ended before Papote restarted.",

  "failed.start": "{name} did not start: {reason}",
  "failed.stop": "{name} was not stopped: {reason}",
  "failed.restart": "{name} was not restarted: {reason}",
  "failed.allow": "{name} was not allowed: {reason}",
  "failed.delete": "{name} was not deleted: {reason}",
  "failed.save": "The script was not saved: {reason}",

  "start.named": "Start {name}",
  "stop.named": "Stop {name}",

  "menu.of": "Actions of {name}",
  "menu.ofMany.one": "Actions of {count} script",
  "menu.ofMany.other": "Actions of {count} scripts",
  "menu.open": "Open",
  "menu.review": "Review and allow…",
  "menu.delete": "Delete…",
  "menu.start.one": "Start {count} script",
  "menu.start.other": "Start {count} scripts",
  "menu.stop.one": "Stop {count} script",
  "menu.stop.other": "Stop {count} scripts",
  "menu.restart.one": "Restart {count} script",
  "menu.restart.other": "Restart {count} scripts",
  "menu.allow.one": "Allow {count} script",
  "menu.allow.other": "Allow {count} scripts",
  "menu.deleteMany.one": "Delete {count} script…",
  "menu.deleteMany.other": "Delete {count} scripts…",
  "many.title.one": "{count} script selected",
  "many.title.other": "{count} scripts selected",
  "many.hint": "Each button acts on the scripts it applies to. Click a script to show it alone.",
  "deleteMany.title.one": "Delete {count} script?",
  "deleteMany.title.other": "Delete {count} scripts?",
  "deleteMany.text": "Removes {names} from {path}. The file is shared through git, so they go for everyone who pulls.",
  "deleteMany.idle": "Their past runs and their stored logs go with them.",
  "deleteMany.running.one": "{count} is running: Delete stops it first. Their past runs and their stored logs go with them.",
  "deleteMany.running.other": "{count} are running: Delete stops them first. Their past runs and their stored logs go with them.",
  "reason.needsOk": "it needs your OK first: choose Allow.",
  "reason.changed": "the scripts file changed since it was shown. The list is up to date now: look again.",
  "reason.unknown": "the script is no longer in the file.",
  "reason.unreadable": "the scripts file cannot be read, so nothing is written over it.",
  "reason.exists": "a script already has that name (names are unique, ignoring case).",
} as const;

export type Key = keyof typeof EN;

/** The words by locale, through the SDK: `fr-CA`, then `fr`, then `en`. */
const WORDS = catalogue<Key>(EN);

export type Vars = Record<string, string | number>;

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Vars): string;
  /** The plural form of `key` for `count` (`menu.start` for `menu.start.one` / `menu.start.other`). */
  plural(key: PluralBase<Key>, count: number, vars?: Vars): string;
  /** Names in a sentence: `dev, test and docs`. */
  list(items: readonly string[]): string;
  /** A moment: the time alone today, else the date and time. */
  when(ms: number, now: number): string;
  /** A time of day with its seconds, 24-hour, as the log's time column shows it. */
  clock(ms: number): string;
  /** A length of time, in its largest whole unit (`12 min`, `3 hr`). */
  duration(ms: number): string;
  /** A size in bytes, in its largest unit (`48 kB`). */
  bytes(n: number): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words = WORDS(loc);
  const format = formats(loc);
  // As the log widget's time column draws it (shell/src/log/follow.ts), so a divider matches its lines.
  const seconds = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" });
  const names = new Intl.ListFormat(loc, { type: "conjunction" });
  return {
    locale: loc,
    t: words.t,
    plural: words.plural,
    list: (items) => names.format(items),
    when: format.when,
    clock: (ms) => seconds.format(ms),
    duration: format.duration,
    bytes: format.bytes,
  };
}
