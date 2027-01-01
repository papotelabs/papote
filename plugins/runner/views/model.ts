// What the Runner tab reads from the backend's `scripts` answer (wiki: Runner plugin, Scripts,
// Approval, Runs), checked and reshaped for drawing: each script's state, its line, the old and new
// lines of a changed script, the script an address selects, and how often to read again. Pure, so
// it is tested without a shell.

/** A run's state, as the core's table gives it. */
export type RunState = "running" | "stopping" | "succeeded" | "failed" | "stopped";

/** A run of a script, as the list shows it. */
export interface Run {
  id: string;
  script: string;
  state: RunState;
  pid: number | null;
  startedAt: number;
  endedAt: number | null;
  exitCode: number | null;
  owner: "person" | "agent";
  /** An agent's run: its conversation's title, when the core gave one. */
  title: string | null;
  /** A run in an agent's own folder (a worktree script's): that folder, relative to the workspace. */
  worktree: string | null;
  /** Papote stopped it itself, not a Stop: `worktree-end`, its folder's conversation ended. */
  stoppedBy: StoppedBy | null;
}

/** Why Papote stopped a run itself (the core's `stoppedBy`); a value this version does not know reads as none. */
export type StoppedBy = "worktree-end";

/** The core's `stoppedBy`, or null when it is none this version knows. */
export function asStoppedBy(v: unknown): StoppedBy | null {
  return v === "worktree-end" ? v : null;
}

/** A variable the script adds to the person's environment. */
export type EnvVar = [name: string, value: string];

/** A script as the person last wrote or allowed it, for the old line of a changed one. */
export interface Approved {
  line: string;
  /** The program then each argument, as the core gets them; null when the backend gave none. */
  words: string[] | null;
  cwd: string | null;
  env: EnvVar[];
  /** An agent's start runs it in the agent's own folder. */
  worktree: boolean;
}

/** A script the backend could read as a script. */
export interface ValidScript {
  valid: true;
  name: string;
  line: string;
  /** The program then each argument, exactly as they run: what **Allow** shows, one by one. */
  words: string[];
  cwd: string | null;
  env: EnvVar[];
  /** An agent's start runs it in the agent's own folder (a Git worktree), as a run of its own. */
  worktree: boolean;
  digest: string;
  needsOk: boolean;
  /** For a script that needs the person's OK again: what they last approved. */
  allowed: Approved | null;
  /** For a script that needs the person's OK: an agent's `save_script` wrote this very line. */
  savedBy: SavedBy | null;
  /** For a script that needs the person's OK: they declined this very line on a card. */
  declined: boolean;
  /** For an allowed script: an agent's `allow_script` allowed it as it is, not the person. */
  allowedBy: SavedBy | null;
  /** Its live or last run in the workspace folder. */
  run: Run | null;
  /** Its live runs in agents' own folders, oldest first. */
  worktreeRuns: Run[];
}

/** Who saved a script that needs the person's OK, or allowed one: an agent, in a conversation when known. */
export interface SavedBy {
  title: string | null;
  at: number | null;
}

/** An entry of the file that is not a script as written. */
export interface InvalidScript {
  valid: false;
  name: string | null;
  problem: string;
  /** What could be read of it, to fill the form that writes it again. */
  draft: Approved;
  run: Run | null;
  worktreeRuns: Run[];
}

export type Entry = ValidScript | InvalidScript;

/** The whole listing. */
export interface Listing {
  file: "missing" | "read" | "unreadable";
  version: string | null;
  path: string;
  problem: string | null;
  scripts: Entry[];
  runsProblem: string | null;
  runs: Run[];
}

/** What a script's row and head say it is. */
export type Shown = RunState | "never" | "needs-ok" | "invalid";

const RUN_STATES: ReadonlySet<string> = new Set(["running", "stopping", "succeeded", "failed", "stopped"]);

type Obj = Record<string, unknown>;

function obj(v: unknown): Obj | null {
  return typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Obj) : null;
}

function str(v: unknown): string | null {
  return typeof v === "string" ? v : null;
}

function num(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v) ? v : null;
}

/**
 * A word of a command line, quoted when it holds a space or is empty, as the backend splits. A
 * word holding a `"` cannot be written in a line: it is shown as a JSON string, `"a\" \"b"`, so
 * it never reads as several words.
 */
function word(w: string): string {
  if (w.includes('"')) return JSON.stringify(w);
  return w === "" || /\s/.test(w) ? `"${w}"` : w;
}

/** The program and arguments of a `{ program, args }` command, or null. */
function partsOf(v: unknown): string[] | null {
  const o = obj(v);
  const program = str(o?.program);
  if (program === null) return null;
  const args = Array.isArray(o?.args) ? o.args.filter((a): a is string => typeof a === "string") : [];
  return [program, ...args];
}

/** The text of a `command` as the file holds it: a line, or `{ program, args }` joined. */
export function commandText(v: unknown): string {
  if (typeof v === "string") return v.trim();
  return (partsOf(v) ?? []).map(word).join(" ");
}

/** The program then the arguments the backend listed (`program`, `args`), or null. */
function wordsOf(o: Obj): string[] | null {
  return partsOf({ program: o.program, args: o.args });
}

/**
 * Control characters (a line break, a tab), characters that reorder the text around them (bidi
 * embeddings, overrides and isolates), characters that draw as nothing (zero-width spaces and
 * joiners, a soft hyphen, the byte-order mark, tag characters), and spaces other than U+0020.
 * The backend refuses them in what runs; drawn, each is written out instead.
 */
const HIDDEN = /[\p{Cc}\p{Cf}\u{2028}\u{2029}\u{a0}\u{1680}\u{2000}-\u{200a}\u{202f}\u{205f}\u{3000}]/gu;

/**
 * `text` as it must be read before it is allowed: each character [`HIDDEN`] names written out as
 * `⟨U+202E⟩`, and a space at either end as `⟨U+0020⟩`, so nothing in it hides, moves or breaks.
 */
export function visible(text: string): string {
  const code = (c: string) => `⟨U+${(c.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, "0")}⟩`;
  const shown = text.replace(HIDDEN, code);
  const lead = shown.length - shown.trimStart().length;
  const trail = lead === shown.length ? 0 : shown.length - shown.trimEnd().length;
  return code(" ").repeat(lead) + shown.slice(lead, shown.length - trail) + code(" ").repeat(trail);
}

function compareKeys(a: string, b: string): number {
  if (a === b) return 0;
  return a < b ? -1 : 1;
}

function envOf(v: unknown): EnvVar[] {
  const o = obj(v);
  if (!o) return [];
  return Object.entries(o)
    .filter((e): e is [string, string] => typeof e[1] === "string")
    .sort((a, b) => compareKeys(a[0], b[0]));
}

/** A run record of the core, or null when it is not one. */
export function asRun(v: unknown): Run | null {
  const o = obj(v);
  const id = str(o?.id);
  const script = str(o?.script);
  const state = str(o?.state);
  const startedAt = num(o?.startedAt);
  if (!o || id === null || script === null || state === null || !RUN_STATES.has(state) || startedAt === null) return null;
  return {
    id,
    script,
    state: state as RunState,
    pid: num(o.pid),
    startedAt,
    endedAt: num(o.endedAt),
    exitCode: num(o.exitCode),
    owner: obj(o.owner)?.kind === "agent" ? "agent" : "person",
    title: str(obj(o.owner)?.title),
    worktree: str(o.worktree),
    stoppedBy: asStoppedBy(o.stoppedBy),
  };
}

/** The runs of a list, those that are not left out. */
function runsOf(v: unknown): Run[] {
  return Array.isArray(v) ? v.map(asRun).filter((r): r is Run => r !== null) : [];
}

function asApproved(v: unknown): Approved | null {
  const o = obj(v);
  if (!o) return null;
  return { line: commandText(o.command), words: wordsOf(o) ?? partsOf(o.command), cwd: str(o.cwd), env: envOf(o.env), worktree: o.worktree === true };
}

/** A script as the backend lists it (the tab's list, the `allow` card's data), or null when it is not one. */
export function asEntry(v: unknown): Entry | null {
  const o = obj(v);
  if (!o) return null;
  const run = asRun(o.run);
  const worktreeRuns = runsOf(o.worktreeRuns);
  if (o.approval === "invalid") {
    const draft = asApproved(o.raw) ?? { line: "", words: null, cwd: null, env: [], worktree: false };
    return { valid: false, name: str(o.name), problem: str(o.problem) ?? "", draft, run, worktreeRuns };
  }
  const name = str(o.name);
  const digest = str(o.digest);
  const words = wordsOf(o);
  if (name === null || digest === null || words === null || (o.approval !== "allowed" && o.approval !== "needs-ok")) return null;
  return {
    valid: true,
    name,
    line: str(o.line) ?? commandText(o.command),
    words,
    cwd: str(o.cwd),
    env: envOf(o.env),
    worktree: o.worktree === true,
    digest,
    needsOk: o.approval === "needs-ok",
    allowed: o.approval === "needs-ok" ? asApproved(o.allowed) : null,
    savedBy: o.approval === "needs-ok" ? asSavedBy(o.savedBy) : null,
    declined: o.approval === "needs-ok" && o.declined === true,
    allowedBy: o.approval === "allowed" ? asSavedBy(o.allowedBy) : null,
    run,
    worktreeRuns,
  };
}

function asSavedBy(v: unknown): SavedBy | null {
  const o = obj(v);
  if (o?.by !== "agent") return null;
  return { title: str(o.title), at: typeof o.at === "number" && Number.isFinite(o.at) ? o.at : null };
}

/** The backend's `scripts` answer, checked; null when it is not shaped as one. */
export function asListing(v: unknown): Listing | null {
  const o = obj(v);
  const file = obj(o?.file);
  const state = str(file?.state);
  const path = str(file?.path);
  if (!o || !file || path === null || (state !== "missing" && state !== "read" && state !== "unreadable") || !Array.isArray(o.scripts)) return null;
  return {
    file: state,
    version: str(file.version),
    path,
    problem: str(file.problem),
    scripts: o.scripts.map(asEntry).filter((e): e is Entry => e !== null),
    runsProblem: str(o.runsProblem),
    runs: runsOf(o.runs),
  };
}

/** The last name of a worktree run's folder, which tells it from the others: `fix-login`. */
export function worktreeLabel(folder: string): string {
  const names = folder.split(/[\\/]/).filter((n) => n !== "");
  return names[names.length - 1] ?? folder;
}

/** A script's name folded as the backend compares names: ignoring case. */
export function keyOf(name: string): string {
  return name.toLowerCase();
}

/** The entry named `name`, ignoring case. */
export function find(listing: Listing, name: string): Entry | undefined {
  const key = keyOf(name);
  return listing.scripts.find((e) => e.name !== null && keyOf(e.name) === key);
}

export function isLive(run: Run | null): boolean {
  return run?.state === "running" || run?.state === "stopping";
}

/** What the entry's row and head say it is. */
export function shownOf(e: Entry): Shown {
  if (!e.valid) return "invalid";
  if (isLive(e.run)) return (e.run as Run).state;
  if (e.needsOk) return "needs-ok";
  return e.run?.state ?? "never";
}

/** One line of the old-and-new table of a changed script. */
export interface Change {
  kind: "removed" | "added" | "same";
  /** `worktree`: the mark, whose value is `on`; a script without it has no line of it. */
  field: "command" | "folder" | "env" | "worktree";
  value: string;
  /** A command's program and arguments, each shown apart, when known. */
  words?: string[];
}

/** The lines of `before` and `after` side by side: each field the same, or its old line then its new one. */
export function changes(before: Approved, after: Pick<Approved, "line" | "cwd" | "env" | "worktree"> & { words: string[] | null }): Change[] {
  const out: Change[] = [];
  const field = (f: Change["field"], old: string, now: string) => {
    if (old === now) {
      if (now !== "") out.push({ kind: "same", field: f, value: now });
      return;
    }
    if (old !== "") out.push({ kind: "removed", field: f, value: old });
    if (now !== "") out.push({ kind: "added", field: f, value: now });
  };
  // Two commands are the same when their words are: a line and its `{ program, args }` alike.
  const key = (c: { line: string; words: string[] | null }) => (c.words ? JSON.stringify(c.words) : c.line);
  field("command", key(before), key(after));
  for (const c of out) {
    const of = c.kind === "removed" ? before : after;
    c.value = of.line;
    if (of.words) c.words = of.words;
  }
  field("folder", before.cwd ?? "", after.cwd ?? "");
  field("worktree", before.worktree ? "on" : "", after.worktree ? "on" : "");
  const names = [...new Set([...before.env, ...after.env].map(([n]) => n))].sort((a, b) => a.localeCompare(b));
  for (const n of names) {
    const old = before.env.find(([k]) => k === n);
    const now = after.env.find(([k]) => k === n);
    field("env", old ? `${n}=${old[1]}` : "", now ? `${n}=${now[1]}` : "");
  }
  return out;
}

/** The `query` of a tab's context (its address), read as untrusted: anything else is none. */
export function queryOf(context: unknown): Record<string, unknown> {
  return obj(obj(context)?.query) ?? {};
}

/**
 * Whether **Allow** must say what it does not cover (what the project's files make the command
 * do). Left out only when that surely does not apply: a program given as a bare name (no slash or
 * backslash) whose only argument is `--version` or `--help`, with no environment added. When
 * unsure, it is said.
 */
export function warnsOfProject(e: Pick<ValidScript, "words" | "env">): boolean {
  const [program = "", ...args] = e.words;
  const harmless = args.length === 1 && (args[0] === "--version" || args[0] === "--help");
  return !(harmless && program !== "" && !/[\\/]/.test(program) && e.env.length === 0);
}

/** What an address asks: `?script=<name>` a script, `?run=<id>` the script of a run. */
export type AddressPick =
  | { kind: "none" }
  | { kind: "script"; name: string }
  | { kind: "no-script"; name: string }
  | { kind: "no-run"; id: string };

/** The script the address's `query` selects in `listing`, or why it selects none. Never starts anything. */
export function pickOf(query: Record<string, unknown>, listing: Listing): AddressPick {
  const script = str(query.script);
  if (script !== null && script !== "") {
    const e = find(listing, script);
    return e?.name ? { kind: "script", name: e.name } : { kind: "no-script", name: script };
  }
  const run = str(query.run);
  if (run !== null && run !== "") {
    const r = listing.runs.find((x) => x.id === run);
    const e = r ? find(listing, r.script) : undefined;
    return e?.name ? { kind: "script", name: e.name } : { kind: "no-run", id: run };
  }
  return { kind: "none" };
}

/**
 * The address of script `name` as the tab shows it: `?script=`, with `view=history` in History and
 * `run=` for the past run open there. A `run` alone (older links) opens History too.
 */
export function scriptAddress(name: string, view: "run" | "history", run: string | null = null): Record<string, string> {
  if (view === "run") return { script: name };
  return run === null ? { script: name, view } : { script: name, view, run };
}

/** How long to wait before reading the list again: soon while a run is live, to see it end. */
export function pollDelay(listing: Listing | null): number {
  return listing?.scripts.some((e) => isLive(e.run) || e.worktreeRuns.length > 0) ? 2000 : 30_000;
}
