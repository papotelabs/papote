// The Runner tab's words, by key with named placeholders, and the locale's numbers, times and
// durations (wiki: UI component guidelines › 1. Text: i18n). English only until Papote gives
// plugins catalogues: a locale without its own falls back to `en`, while numbers and dates follow
// the view's locale all the same. The pattern is the Terminal's `views/strings.ts`.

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
  "row.live": "{state} {duration}",
  underMinute: "under a minute",
  "row.ended": "{state} {when}",

  start: "Start",
  stop: "Stop",
  restart: "Restart",
  edit: "Edit",
  delete: "Delete",
  "edit.named": "Edit {name}",
  "delete.named": "Delete {name}",
  "start.needsOk": "Allow it first",
  "restart.hint": "Stop, then start again: a new run",
  "stop.hint": "Ends the whole process tree",

  "meta.folder": "Folder {folder}",
  "meta.workspace": "the workspace",
  "meta.run": "run {id}",
  "meta.pid": "pid {pid}",
  "meta.runningFor": "running for {duration}",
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
  "log.skipped": "The first {size} of this log are not shown here.",
  "log.removed": "This run's stored log was removed: by its age, the space logs may take, or Delete log.",
  "log.problem": "The log could not be read: {reason}",
  "log.refused": "The log refused output: {message}",
  "log.badAnswer": "the backend's answer was not a log read",
  "failure.title": "{name} failed: exit code {code}",
  "failure.titleNoCode": "{name} failed",
  "failure.when": "At {time}, after {duration}.",
  "failure.lines": "The last error lines",
  "failure.find": "Find this line in the log",
  "hist.label": "Past runs of {name}",
  "hist.run": "Run",
  "hist.started": "Started",
  "hist.took": "Took",
  "hist.exit": "Exit",
  "hist.by": "Started by",
  "hist.log": "Log",
  "hist.soFar": "{duration} so far",
  "hist.stateCode": "{state} · {code}",
  "hist.endedOnRestart": "ended when Papote restarted",
  "hist.byYou": "you",
  "hist.byAgent": "an agent",
  "hist.byAgentTitled": "an agent: {title}",
  "hist.live": "live, in Run",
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
  "panel.byYou": "started by you",
  "panel.live": "{state} · {by}",
  "panel.endedCode": "{state} {when} · exit code {code}",
  "panel.endedOnRestart": "ended {when}, when Papote restarted",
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
  "ok.commandNote": "Run as it is written, with no shell.",
  "ok.folder": "Folder",
  "ok.env": "Environment",
  "ok.envNote": "Added to yours.",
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
  "reason.needsOk": "it needs your OK first: choose Allow.",
  "reason.changed": "the scripts file changed since it was shown. The list is up to date now: look again.",
  "reason.unknown": "the script is no longer in the file.",
  "reason.unreadable": "the scripts file cannot be read, so nothing is written over it.",
  "reason.exists": "a script already has that name (names are unique, ignoring case).",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

export type Vars = Record<string, string | number>;

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Vars): string;
  /** A moment: the time alone today, else the date and time. */
  when(ms: number, now: number): string;
  /** A time of day with its seconds, 24-hour, as the log's time column shows it. */
  clock(ms: number): string;
  /** A length of time, in its largest whole unit (`12 min`, `3 hr`). */
  duration(ms: number): string;
  /** A live run's age: whole minutes at least, since the tab redraws it once a minute. */
  age(ms: number): string;
  /** A size in bytes, in its largest unit (`48 kB`). */
  bytes(n: number): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const render = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = (text: string, vars: Vars = {}) =>
    text.replace(/\{(\w+)\}/g, (all, name: string) => {
      const v = Object.hasOwn(vars, name) ? vars[name] : undefined;
      return v === undefined ? all : render(v);
    });
  const time = new Intl.DateTimeFormat(loc, { timeStyle: "short" });
  // As the log widget's time column draws it (shell/src/log/follow.ts), so a divider matches its lines.
  const seconds = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" });
  const dateTime = new Intl.DateTimeFormat(loc, { dateStyle: "medium", timeStyle: "short" });
  const unit = (u: string) => new Intl.NumberFormat(loc, { style: "unit", unit: u, unitDisplay: "short", maximumFractionDigits: 0 });
  const units = {
    second: unit("second"), minute: unit("minute"), hour: unit("hour"), day: unit("day"),
    byte: unit("byte"), kilobyte: unit("kilobyte"), megabyte: unit("megabyte"),
  };
  const duration = (ms: number) => {
    const s = Math.max(0, Math.floor(ms / 1000));
    if (s < 60) return units.second.format(s);
    if (s < 3600) return units.minute.format(Math.floor(s / 60));
    if (s < 48 * 3600) return units.hour.format(Math.floor(s / 3600));
    return units.day.format(Math.floor(s / 86400));
  };
  return {
    locale: loc,
    t: (key, vars) => fill(words[key], vars),
    when: (ms, now) => (sameDay(ms, now) ? time : dateTime).format(ms),
    clock: (ms) => seconds.format(ms),
    duration,
    age: (ms) => (ms < 60_000 ? fill(words.underMinute) : duration(ms)),
    bytes: (n) => {
      const size = Math.max(0, n);
      if (size < 1000) return units.byte.format(size);
      if (size < 1_000_000) return units.kilobyte.format(size / 1000);
      return units.megabyte.format(size / 1_000_000);
    },
  };
}

function sameDay(a: number, b: number): boolean {
  const x = new Date(a);
  const y = new Date(b);
  return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate();
}

/** `locale` when `Intl` knows it, else `en`. */
function supported(locale: string): string {
  try {
    return Intl.NumberFormat.supportedLocalesOf([locale]).length > 0 ? locale : "en";
  } catch {
    return "en";
  }
}
