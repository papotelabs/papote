// A stand-in for the Runner's backend (backend/src/plugin.rs) for the tab's tests: the scripts,
// the person's approvals and the runs in memory, answering `scripts`, `runs`, `save`, `delete`, `allow`,
// `script`, `start`, `restart`, `stop`, `log`, `history`, `deleteLog` and `tail` as the handlers do, with their
// refusals as thrown errors.

import type { Handler } from "./fakeShell.ts";

export interface FakeScript {
  name: string;
  /** A line, split at spaces here; or the object form, taken whole. */
  command: string | { program: string; args: string[] };
  cwd?: string;
  env?: Record<string, string>;
  /** An agent's start runs it in its own folder. */
  worktree?: boolean;
}

export interface FakeRun {
  id: string;
  script: string;
  owner: { kind: "person" | "agent" };
  state: string;
  pid: number;
  startedAt: number;
  endedAt?: number;
  exitCode?: number;
  /** A run in an agent's own folder, labelled as the backend labels it. */
  worktree?: string;
}

/** A refusal with the `data.reason` the real handlers give. */
export class Refusal extends Error {
  readonly reason: string;

  constructor(reason: string, message: string) {
    super(message);
    this.reason = reason;
  }
}

const PATH = ".papote/runner/runner.json";

function digestOf(s: FakeScript): string {
  // As the backend's: the mark is added only when set, so a script without it keeps its digest.
  return JSON.stringify([s.name, s.command, s.cwd ?? "", s.env ?? {}, ...(s.worktree === true ? [{ worktree: true }] : [])]);
}

const isLiveRun = (r: FakeRun): boolean => r.state === "running" || r.state === "stopping";

/** The program then the arguments, as the backend's `split` or the object form gives them. */
function wordsOf(command: FakeScript["command"]): string[] {
  return typeof command === "string" ? command.split(" ") : [command.program, ...command.args];
}

/** As `Script::line`: a line as written, or the words joined, null when one holds a `"`. */
function lineOf(command: FakeScript["command"]): string | null {
  if (typeof command === "string") return command;
  const words = wordsOf(command);
  if (words.some((w) => w.includes('"'))) return null;
  return words.map((w) => (w === "" || /\s/.test(w) ? `"${w}"` : w)).join(" ");
}

/** A script as `listed` gives it, its words beside it. */
function withWords(s: FakeScript): Record<string, unknown> {
  const [program, ...args] = wordsOf(s.command);
  return { ...s, program, args };
}

export class FakeBackend {
  scripts: FakeScript[];
  /** The digest each script was approved with, by name folded. */
  approved = new Map<string, string>();
  /** What each approval was of, for a changed script's old line. */
  approvedScript = new Map<string, FakeScript>();
  runs: FakeRun[] = [];
  /** An agent's `save_script` of a script, by name folded, as `listed` gives it. */
  savedBy = new Map<string, { by: "agent"; conversation: string | null; title: string | null; at: number }>();
  /** An agent's `allow_script` of a script, by name folded, as `listed` gives it while the line is the one it allowed. */
  allowedBy = new Map<string, { by: "agent"; conversation: string | null; title: string | null; at: number }>();
  /** The digest the person declined on a card, by name folded. */
  declined = new Map<string, string>();
  version = 1;
  missing = false;
  private nextRun = 1;

  constructor(scripts: FakeScript[] = [], approve: string[] = scripts.map((s) => s.name)) {
    this.scripts = scripts;
    for (const s of scripts.filter((x) => approve.includes(x.name))) this.approve(s);
  }

  approve(s: FakeScript): void {
    this.approved.set(s.name.toLowerCase(), digestOf(s));
    this.approvedScript.set(s.name.toLowerCase(), { ...s });
    this.allowedBy.delete(s.name.toLowerCase());
    this.declined.delete(s.name.toLowerCase());
  }

  /** The script by name, checked as `allow` and `decline` check it: known, and the line that was shown. */
  private shown(args: Record<string, unknown>, verb: string): FakeScript {
    const s = this.find(String(args.name));
    if (!s) throw new Refusal("unknown", `there is no script ${String(args.name)}`);
    if (digestOf(s) !== args.digest) throw new Refusal("changed", `${s.name} changed in ${PATH} since it was shown: look at it again before ${verb} it`);
    return s;
  }

  /** An agent's `allow_script` of `s`, from the conversation titled `title`. */
  agentAllows(s: FakeScript, title: string | null): void {
    this.approve(s);
    this.allowedBy.set(s.name.toLowerCase(), { by: "agent", conversation: "c_1", title, at: Date.now() });
  }

  private find(name: string): FakeScript | undefined {
    return this.scripts.find((s) => s.name.toLowerCase() === name.toLowerCase());
  }

  /** The script's live run in the workspace folder: a worktree's run is another run of the core. */
  private liveRun(name: string): FakeRun | undefined {
    return this.runs.find((r) => r.script.toLowerCase() === name.toLowerCase() && r.worktree === undefined && isLiveRun(r));
  }

  private listed(s: FakeScript): Record<string, unknown> {
    const key = s.name.toLowerCase();
    const ok = this.approved.get(key) === digestOf(s);
    const mine = this.runs.filter((r) => r.script.toLowerCase() === key);
    const here = mine.filter((r) => r.worktree === undefined);
    const run = this.liveRun(s.name) ?? here.sort((a, b) => b.startedAt - a.startedAt)[0] ?? null;
    const worktreeRuns = mine.filter((r) => r.worktree !== undefined && isLiveRun(r)).sort((a, b) => a.startedAt - b.startedAt);
    return {
      name: s.name, command: s.command, line: lineOf(s.command), program: wordsOf(s.command)[0], args: wordsOf(s.command).slice(1),
      cwd: s.cwd ?? null, env: s.env ?? {}, worktree: s.worktree === true, digest: digestOf(s), run, worktreeRuns,
      approval: ok ? "allowed" : "needs-ok",
      ...(ok ? {} : { allowed: this.approvedScriptListed(key), savedBy: this.savedBy.get(key) ?? null }),
      ...(!ok && this.declined.get(key) === digestOf(s) ? { declined: true } : {}),
      ...(ok && this.allowedBy.has(key) ? { allowedBy: this.allowedBy.get(key) } : {}),
    };
  }

  /** As the `script` handler: one script as listed, without its runs, or null. */
  scriptNow(name: string): { script: Record<string, unknown> | null } {
    const s = this.find(name);
    if (!s) return { script: null };
    const { run: _run, worktreeRuns: _runs, ...shown } = this.listed(s);
    return { script: shown };
  }

  private approvedScriptListed(key: string): Record<string, unknown> | null {
    const s = this.approvedScript.get(key);
    return s ? withWords(s) : null;
  }

  private checkVersion(args: Record<string, unknown>): void {
    if (args.version !== undefined && args.version !== String(this.version)) throw new Refusal("changed", `${PATH} changed since it was read: look at it again`);
  }

  private startRun(name: string): FakeRun {
    const s = this.find(name);
    if (!s) throw new Refusal("unknown", `there is no script ${name} in ${PATH}`);
    if (this.approved.get(s.name.toLowerCase()) !== digestOf(s)) throw new Refusal("needs-ok", `${s.name} needs your OK before it can run: open it in the Runner tab and choose Allow`);
    const live = this.liveRun(s.name);
    if (live) throw new Error(`${s.name} is already running as ${live.id}`);
    const run: FakeRun = { id: `x_${this.nextRun++}`, script: s.name, owner: { kind: "person" }, state: "running", pid: 18244, startedAt: Date.now() };
    this.runs.push(run);
    return run;
  }

  private stopRun(id: string): FakeRun {
    const run = this.runs.find((r) => r.id === id);
    if (!run) throw new Error(`there is no run ${id}`);
    run.state = "stopped";
    run.endedAt = Date.now();
    return run;
  }

  handlers(): Record<string, Handler> {
    return {
      scripts: () => ({
        file: { state: this.missing ? "missing" : "read", version: this.missing ? null : String(this.version), path: PATH, problem: null },
        scripts: this.scripts.map((s) => this.listed(s)),
        runs: this.runs,
      }),
      // As the real handler: the runs as last read, never asking the core.
      runs: () => ({ runs: this.runs }),
      save: (args) => {
        this.checkVersion(args);
        const s: FakeScript = { name: String(args.name), command: String(args.command) };
        if (typeof args.cwd === "string") s.cwd = args.cwd;
        if (args.env) s.env = args.env as Record<string, string>;
        if (args.worktree === true) s.worktree = true;
        const at = typeof args.previous === "string" ? this.scripts.findIndex((x) => x.name.toLowerCase() === String(args.previous).toLowerCase()) : -1;
        const clash = this.scripts.findIndex((x) => x.name.toLowerCase() === s.name.toLowerCase());
        if (clash >= 0 && clash !== at) throw new Refusal("exists", `there is already a script named ${s.name}: names are unique, ignoring case`);
        if (at >= 0) this.scripts[at] = s;
        else this.scripts.push(s);
        this.missing = false;
        this.version += 1;
        this.approve(s);
        return { version: String(this.version), script: this.listed(s), running: this.liveRun(String(args.previous ?? s.name)) !== undefined };
      },
      delete: (args) => {
        this.checkVersion(args);
        const name = String(args.name);
        const live = this.liveRun(name);
        if (live) this.stopRun(live.id);
        this.scripts = this.scripts.filter((s) => s.name.toLowerCase() !== name.toLowerCase());
        this.runs = this.runs.filter((r) => r.script.toLowerCase() !== name.toLowerCase());
        this.version += 1;
        return { version: String(this.version), stopped: live?.id ?? null, forgotten: 0 };
      },
      allow: (args) => {
        const s = this.shown(args, "allowing");
        this.approve(s);
        return { script: this.listed(s) };
      },
      decline: (args) => {
        const s = this.shown(args, "declining");
        if (this.approved.get(s.name.toLowerCase()) !== digestOf(s)) this.declined.set(s.name.toLowerCase(), digestOf(s));
        return this.scriptNow(s.name);
      },
      script: (args) => this.scriptNow(String(args.name)),
      start: (args) => this.startRun(String(args.name)),
      restart: (args) => {
        const live = this.liveRun(String(args.name));
        if (live) this.stopRun(live.id);
        return this.startRun(String(args.name));
      },
      stop: (args) => this.stopRun(String(args.run)),
      log: (args) => this.page(String(args.run), typeof args.from === "number" ? args.from : undefined),
      history: (args) => ({ runs: this.runs.filter((r) => r.script.toLowerCase() === String(args.name).toLowerCase()).map((r) => ({ log: this.removed.has(r.id) ? "removed" : "kept", logSize: this.size(r.id), ...r })) }),
      deleteLog: (args) => {
        const run = String(args.run);
        if (this.logFails) throw new Error(this.logFails);
        this.stored.delete(run);
        this.removed.add(run);
        return { run };
      },
      tail: (args) => ({ run: this.runs.find((r) => r.id === args.run) ?? null, lines: this.tailLines }),
    };
  }

  /** Each run's stored log, a JSON line a record, as backend/src/stored.rs keeps it. */
  stored = new Map<string, string[]>();
  /** The runs whose log was deleted. */
  removed = new Set<string>();
  /** Why `log` and `deleteLog` fail, when they should. */
  logFails: string | null = null;
  /** Records a page holds at most, to make several pages. */
  pageRecords = 1000;
  /** What `tail` answers. */
  tailLines: { text: string; stream: string }[] = [];

  size(run: string): number {
    return (this.stored.get(run) ?? []).reduce((n, l) => n + l.length + 1, 0);
  }

  /** Stores `records` as the backend's timer does: the `run.log` event's data that says so. */
  store(run: string, records: unknown[]): { run: string; at: number; next: number; records: unknown[] } {
    const at = this.size(run);
    const lines = this.stored.get(run) ?? [];
    lines.push(...records.map((r) => JSON.stringify(r)));
    this.stored.set(run, lines);
    return { run, at, next: this.size(run), records };
  }

  /** As the `log` handler answers. */
  private page(run: string, from: number | undefined): unknown {
    if (this.logFails) throw new Error(this.logFails);
    const lines = this.stored.get(run);
    const start = from ?? 0;
    if (!lines) return { run, state: this.removed.has(run) ? "removed" : "none", from: start, next: start, size: 0, skipped: 0, records: [] };
    let at = 0;
    let i = 0;
    while (at < start && i < lines.length) at += (lines[i++] as string).length + 1;
    const records: unknown[] = [];
    let next = at;
    for (const l of lines.slice(i, i + this.pageRecords)) {
      records.push(JSON.parse(l));
      next += l.length + 1;
    }
    return { run, state: "kept", from: start, next, size: this.size(run), skipped: 0, records };
  }
}
