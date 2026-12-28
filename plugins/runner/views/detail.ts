// The right side of the Runner tab for the selected script (wiki: Runner plugin, The Runner tab):
// its `ui-page-header` (name; state, command, folder and run as facts; Start / Stop / Restart,
// Edit, Delete as actions),
// the Run and History tabs, a failed run's banner (the mockup's `failed` page), and what Run or
// History holds: **Needs your OK** (the exact command, folder and environment, or the old and new
// lines, with **Allow** and **Edit first**), a script that cannot run, one never run, or the run's
// log, which the tab places itself (runLog.ts) so a redraw of the head never draws it again. Each
// builder takes what it shows and its actions. A `worktree` script's live runs in agents' own
// folders are listed under the head, each marked with its folder, with its log and Stop.

import { el, type Child, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import { findQuery, type TailLine } from "./logModel.ts";
import { changes, isLive, shownOf, visible, warnsOfProject, worktreeLabel, type Approved, type Change, type Entry, type EnvVar, type Run, type SavedBy, type ValidScript } from "./model.ts";
import { stateBadge } from "./rows.ts";
import type { Strings } from "./strings.ts";

export type ScriptView = "run" | "history";

/** A note shown once under the head, after an action. */
export type Note = { kind: "allowed" } | { kind: "saved-running" };

export interface DetailState {
  entry: Entry;
  path: string;
  view: ScriptView;
  busy: boolean;
  note: Note | null;
  runsProblem: string | null;
  /** The last error lines of the run when it failed; null until read. */
  tail: TailLine[] | null;
  /** Why the last error lines could not be read (asked again later), or null. */
  tailProblem: string | null;
  /** Why the log could not be read, or null. */
  logProblem: string | null;
}

export interface DetailActions {
  start(name: string): void;
  stop(runId: string, name: string): void;
  restart(name: string): void;
  edit(entry: Entry): void;
  askDelete(entry: Entry): void;
  cancelDelete(): void;
  /** Deletes what Delete asked about. */
  confirmDelete(): void;
  allow(script: ValidScript): void;
  view(view: ScriptView): void;
  dismissNote(): void;
  /** Shows the line that starts with `query` in the log. */
  find(query: string): void;
  /** Opens a run's log in History (a run in an agent's worktree, which Run does not show). */
  openRun(runId: string): void;
}

/** Start, or Restart and Stop while a run is live: the head's first actions. */
function runItems(e: Entry, s: DetailState, w: Strings): ToolbarItem[] {
  if (!e.valid) return [];
  if (isLive(e.run)) {
    const stopping = e.run?.state === "stopping";
    return [
      { key: "restart", label: w.t("restart"), icon: "rotate-cw", disabled: s.busy || stopping },
      { key: "stop", label: w.t("stop"), icon: "square", disabled: s.busy || stopping },
    ];
  }
  return [{ key: "start", label: w.t("start"), icon: "play", tone: e.needsOk ? "neutral" : "primary", disabled: s.busy || e.needsOk }];
}

/** The page's header: the name, the state and the facts, Start / Stop / Restart, Edit and Delete. */
function head(s: DetailState, a: DetailActions, w: Strings, now: number): ElementNode {
  const e = s.entry;
  const name = e.name ?? w.t("invalid.unnamed");
  const items = runItems(e, s, w);
  if (e.name !== null) {
    items.push(
      { key: "edit", label: w.t("edit.named", { name }), icon: "pencil", iconOnly: true, disabled: s.busy, show: "auto" },
      { key: "delete", label: w.t("delete.named", { name }), icon: "trash-2", iconOnly: true, danger: true, disabled: s.busy, show: "auto" },
    );
  }
  const press = (key: string) => {
    const run = e.run;
    if (key === "start" && e.name !== null) a.start(e.name);
    else if (key === "restart" && e.name !== null) a.restart(e.name);
    else if (key === "stop" && e.name !== null) a.stop(run?.id ?? "", e.name);
    else if (key === "edit") a.edit(e);
    else if (key === "delete") a.askDelete(e);
  };
  const children: ElementNode[] = [el("ui-page-meta", {}, [stateBadge(e, w, now), ...meta(s, w, now)])];
  if (items.length > 0) children.push(el("ui-page-toolbar", { label: w.t("actions.named", { name }), overflowLabel: w.t("moreActions"), items }, [], { press: ({ key }) => press(key) }));
  return el("ui-page-header", { title: name }, children);
}

/** The facts under the name: the command, its folder, and the live or last run. */
function meta(s: DetailState, w: Strings, now: number): Child[] {
  const e = s.entry;
  const facts: Child[] = [];
  if (e.valid) {
    const folder = e.cwd === null ? w.t("meta.workspace") : visible(e.cwd);
    facts.push(el("ui-code", {}, [visible(e.line)]), el("ui-text", { size: "small" }, [w.t("meta.folder", { folder })]));
    if (e.worktree) facts.push(el("ui-text", { size: "small" }, [w.t("meta.worktree")]));
  }
  if (e.valid && e.needsOk) facts.push(el("ui-text", { size: "small", emphasis: "low" }, [approvalText(s, e, w, now)]));
  else {
    if (e.valid && e.allowedBy) facts.push(el("ui-text", { size: "small", emphasis: "low" }, [allowedByText(e.allowedBy, w, now)]));
    if (e.run) facts.push(...runFacts(e.run, w, now));
  }
  return facts;
}

/** "allowed by an agent: <conversation>, <when>", each part when known: an agent's `allow_script`. */
export function allowedByText(by: SavedBy, w: Strings, now: number): string {
  const who = by.title ? w.t("meta.allowedByAgentTitled", { title: by.title }) : w.t("meta.allowedByAgent");
  return by.at === null ? who : w.t("meta.savedWhen", { who, when: w.when(by.at, now) });
}

/** Why the script waits for an OK, as one line. */
function approvalText(s: DetailState, e: ValidScript, w: Strings, now: number): string {
  if (e.savedBy) return savedByText(e.savedBy, w, now);
  return e.allowed ? w.t("meta.changed", { path: s.path }) : w.t("meta.notWritten");
}

/**
 * The facts of the live or last run beside the badge, which alone says its state (and how long a
 * live run has run): an ended run's exit code and how long it took, then who started it.
 */
function runFacts(run: Run, w: Strings, now: number): Child[] {
  const small = (text: string) => el("ui-text", { size: "small" }, [text]);
  const facts: Child[] = run.exitCode !== null ? [small(w.t("meta.exit", { code: String(run.exitCode) }))] : [];
  if (!isLive(run)) facts.push(small(w.t("meta.took", { duration: w.duration((run.endedAt ?? now) - run.startedAt) })));
  facts.push(el("ui-text", { size: "small", emphasis: "low" }, [startedByText(run, w, now)]));
  return facts;
}

/** Who started the run, and when while it is live: the badge has an ended run's time. */
function startedByText(run: Run, w: Strings, now: number): string {
  const agent = run.title ? w.t("meta.byAgentTitled", { title: run.title }) : w.t("meta.byAgent");
  const who = run.owner !== "agent" ? w.t("meta.byYou") : agent;
  return isLive(run) ? w.t("meta.savedWhen", { who, when: w.when(run.startedAt, now) }) : who;
}

/** "saved by an agent: <conversation>, <when>", each part when known. */
function savedByText(by: SavedBy, w: Strings, now: number): string {
  const who = by.title ? w.t("meta.savedByAgentTitled", { title: by.title }) : w.t("meta.savedByAgent");
  return by.at === null ? who : w.t("meta.savedWhen", { who, when: w.when(by.at, now) });
}

function viewTabs(s: DetailState, a: DetailActions, w: Strings): ElementNode {
  return el("ui-tabs", { label: w.t("views.label") }, [
    el("ui-tab", { key: "run", label: w.t("views.run"), icon: "play", current: s.view === "run" }),
    el("ui-tab", { key: "history", label: w.t("views.history"), icon: "clock", current: s.view === "history" }),
  ], { select: ({ key }) => a.view(key === "history" ? "history" : "run") });
}

/**
 * A command as it runs: the program, then each argument in a box of its own, so a quote or a
 * space inside an argument never reads as two; an empty argument says so in words, and a
 * character that would hide, move or break the text is written out ([`visible`]).
 */
export function wordsView(words: readonly string[], w: Strings): ElementNode {
  const one = (word: string) => (word === "" ? el("ui-text", { size: "small", emphasis: "low" }, [w.t("ok.emptyWord")]) : el("ui-code", {}, [visible(word)]));
  return el("ui-row", { gap: 1, wrap: true, align: "center" }, words.map(one));
}

/** The variables a script adds, each on a line of its own, written out where hidden. */
function envView(env: EnvVar[], w: Strings): ElementNode {
  if (env.length === 0) return el("ui-code", {}, [w.t("ok.none")]);
  return el("ui-stack", { gap: 1 }, env.map(([n, v]) => el("ui-code", {}, [`${n}=${visible(v)}`])));
}

/** The exact command, folder and environment of a script never approved. */
export function exactLines(e: ValidScript, w: Strings): ElementNode {
  const row = (field: string, value: Child, note?: string) =>
    el("ui-kv-item", { label: field }, [el("ui-stack", { gap: 1 }, [value, ...(note ? [el("ui-text", { size: "small", emphasis: "low" }, [note])] : [])])]);
  return el("ui-kv", { label: w.t("ok.diff") }, [
    row(w.t("ok.command"), wordsView(e.words, w), w.t("ok.commandNote")),
    row(w.t("ok.folder"), el("ui-code", {}, [e.cwd === null ? w.t("meta.workspace") : visible(e.cwd)])),
    ...(e.worktree ? [row(w.t("ok.worktree"), el("ui-text", {}, [w.t("ok.worktreeOn")]), w.t("ok.worktreeNote"))] : []),
    row(w.t("ok.env"), envView(e.env, w), e.env.length > 0 ? w.t("ok.envNote") : undefined),
  ]);
}

const FIELD = { command: "ok.command", folder: "ok.folder", env: "ok.env", worktree: "ok.worktree" } as const;

/** A changed line's value: the words of a command, the mark in words, or the text. */
function changeValue(c: Change, w: Strings): ElementNode {
  if (c.words) return wordsView(c.words, w);
  if (c.field === "worktree") return el("ui-text", {}, [w.t("ok.worktreeOn")]);
  return el("ui-code", {}, [visible(c.value)]);
}

/** The old and new lines of a script changed since the person approved it. */
export function changedLines(before: Approved, e: ValidScript, w: Strings): ElementNode {
  const mark = (c: Change) => {
    if (c.kind === "same") return el("ui-text", {}, [" "]);
    const removed = c.kind === "removed";
    return el("ui-text", { tone: removed ? "danger" : "success", emphasis: "high" }, [w.t(removed ? "ok.removed" : "ok.added")]);
  };
  const rows = changes(before, e).map((c) => el("ui-table-row", {}, [mark(c), w.t(FIELD[c.field]), changeValue(c, w)]));
  return el("ui-table", { label: w.t("ok.diff"), columns: [{ label: w.t("ok.change") }, { label: w.t("ok.field") }, { label: w.t("ok.value") }] }, rows);
}

/**
 * Why the script waits for an OK, in plain words: who wrote it, or that it changed. `brief`: the
 * card's, which leaves out that an agent may allow it too.
 */
export function waitText(e: ValidScript, path: string, w: Strings, brief = false): string {
  const title = e.savedBy?.title;
  if (title) return w.t(brief ? "card.agentTextTitled" : "ok.agentTextTitled", { title });
  if (e.savedBy) return w.t(brief ? "card.agentText" : "ok.agentText");
  return e.allowed ? w.t("ok.changedText", { path }) : w.t(brief ? "card.newText" : "ok.newText");
}

/** What Allow does not cover, unless it surely does not apply (model.ts `warnsOfProject`). */
export function notCovered(e: ValidScript, w: Strings): ElementNode[] {
  if (!warnsOfProject(e)) return [];
  return [el("ui-panel", { tone: "warning" }, [el("ui-text", { size: "small" }, [w.t("ok.notCovered", { command: visible(e.line) })])])];
}

/** **Needs your OK**: what would run, what Allow does not cover, **Allow** and **Edit first**. */
function needsOk(e: ValidScript, s: DetailState, a: DetailActions, w: Strings): ElementNode {
  const title = e.allowed ? w.t("ok.changedTitle", { name: e.name }) : w.t("ok.newTitle", { name: e.name });
  return el("ui-stack", { gap: 3 }, [
    el("ui-heading", { level: 3 }, [title]),
    el("ui-text", { size: "small" }, [waitText(e, s.path, w)]),
    ...(e.declined ? [el("ui-text", { size: "small", emphasis: "low" }, [w.t("ok.declined")])] : []),
    e.allowed ? changedLines(e.allowed, e, w) : exactLines(e, w),
    ...notCovered(e, w),
    el("ui-row", { gap: 2, wrap: true }, [
      el("ui-button", { tone: "primary", icon: "lock", disabled: s.busy }, [w.t("allow")], { press: () => a.allow(e) }),
      el("ui-button", { emphasis: "low", disabled: s.busy }, [w.t("editFirst")], { press: () => a.edit(e) }),
    ]),
  ]);
}

function invalid(s: DetailState, w: Strings): ElementNode {
  const e = s.entry;
  const name = e.name ?? w.t("invalid.unnamed");
  const problem = e.valid ? "" : e.problem;
  return el("ui-panel", { tone: "danger" }, [
    el("ui-text", { emphasis: "high" }, [w.t("invalid.title", { name })]),
    el("ui-text", { size: "small" }, [w.t("invalid.text", { problem })]),
    el("ui-text", { size: "small" }, [w.t("invalid.fix", { path: s.path })]),
  ]);
}

function noteView(s: DetailState, a: DetailActions, w: Strings): Child[] {
  const n = s.note;
  const e = s.entry;
  if (!n || e.name === null) return [];
  const name = e.name;
  const close = el("ui-icon-button", { icon: "x", label: w.t("dismiss"), size: "small" }, [], { press: () => a.dismissNote() });
  if (n.kind === "allowed") {
    return [el("ui-panel", { tone: "success" }, [el("ui-row", { gap: 2, align: "center", justify: "between" }, [el("ui-text", { size: "small" }, [w.t("ok.allowed", { name })]), close])])];
  }
  if (!isLive(e.run)) return [];
  return [el("ui-panel", { tone: "primary" }, [
    el("ui-row", { gap: 2, align: "center", justify: "between" }, [el("ui-text", { size: "small" }, [w.t("saved.running", { name })]), close]),
    el("ui-row", {}, [el("ui-button", { size: "small", icon: "rotate-cw", disabled: s.busy }, [w.t("restart")], { press: () => a.restart(name) })]),
  ])];
}

/** The run whose log the Run tab shows, or null when it shows something else. */
export function loggedRun(s: Pick<DetailState, "entry" | "view">): Run | null {
  const e = s.entry;
  return s.view === "run" && e.valid && !e.needsOk ? e.run : null;
}

/**
 * What the Run tab holds when it is not a log: why the script cannot run, Needs your OK, or a
 * script never run. History is history.ts's.
 */
export function body(s: DetailState, a: DetailActions, w: Strings): ElementNode {
  const e = s.entry;
  if (!e.valid) return invalid(s, w);
  if (e.needsOk) return needsOk(e, s, a, w);
  return el("ui-empty", { title: w.t("run.neverTitle"), text: w.t("run.neverText", { line: visible(e.line), folder: e.cwd === null ? w.t("meta.workspace") : visible(e.cwd) }), icon: "play" });
}

/**
 * A failed run's last error lines above its log, each finding its line there, or why they could
 * not be read. Null when there is neither: the head already says it failed, with its code and time.
 */
function failure(s: DetailState, a: DetailActions, w: Strings): ElementNode | null {
  const lines = (s.tail ?? []).map((l) =>
    el("ui-row", { gap: 2, align: "center" }, [
      el("ui-icon-button", { icon: "search", label: w.t("failure.find"), size: "small" }, [], { press: () => a.find(findQuery(l.text)) }),
      el("ui-text", { size: "small" }, [l.text]),
    ]),
  );
  if (lines.length === 0 && !s.tailProblem) return null;
  return el("ui-panel", { tone: "danger" }, [
    ...(lines.length > 0 ? [el("ui-stack", { gap: 1 }, [el("ui-text", { size: "small", emphasis: "high" }, [w.t("failure.lines")]), ...lines])] : []),
    ...(s.tailProblem ? [el("ui-text", { size: "small", emphasis: "low" }, [w.t("failure.linesProblem", { reason: s.tailProblem })])] : []),
  ]);
}

/**
 * The script's live runs in agents' worktrees: each its folder's last name, its state and who
 * started it, its log (opened in History) and Stop. The head's Stop and Restart act on the
 * workspace's run only.
 */
function worktreeRunsView(e: Entry, s: DetailState, a: DetailActions, w: Strings): ElementNode | null {
  if (e.worktreeRuns.length === 0 || e.name === null) return null;
  const name = e.name;
  const one = (r: Run) => {
    const folder = r.worktree ?? "";
    const by = r.owner !== "agent" ? w.t("hist.byYou") : r.title ? w.t("hist.byAgentTitled", { title: r.title }) : w.t("hist.byAgent");
    return el("ui-row", { gap: 2, align: "center", wrap: true }, [
      el("ui-badge", { icon: "git-branch" }, [w.t("worktree.mark", { folder: worktreeLabel(folder) })]),
      el("ui-status", { state: r.state }, [w.t("worktree.started", { state: w.t(`state.${r.state}`), by })]),
      el("ui-button", { size: "small", emphasis: "low", icon: "file-text", label: w.t("worktree.logOf", { folder }) }, [w.t("worktree.log")], { press: () => a.openRun(r.id) }),
      el("ui-button", { size: "small", emphasis: "low", icon: "square", label: w.t("worktree.stopOf", { folder }), disabled: s.busy || r.state === "stopping" }, [w.t("worktree.stop")], { press: () => a.stop(r.id, name) }),
    ]);
  };
  return el("ui-stack", { gap: 2 }, [el("ui-text", { size: "small", emphasis: "high" }, [w.t("worktree.title")]), ...e.worktreeRuns.map(one)]);
}

/** A message with a button that closes it, a line of `text` a line of its own. */
export function callout(text: string, tone: "danger" | "warning", close: () => void, w: Strings): ElementNode {
  const lines = text.split("\n");
  const said = lines.length === 1 ? [text] : [el("ui-stack", { gap: 1 }, lines.map((line) => el("ui-text", {}, [line])))];
  return el("ui-callout", { tone, dismissible: true, dismissLabel: w.t("dismiss") }, said, { dismiss: close });
}

/** The note of Delete's confirmation for one script, `running` being 1 when it runs. */
function oneNote(running: number, w: Strings): string {
  return running > 0 ? w.t("delete.running") : w.t("delete.idle");
}

/** The note of Delete's confirmation for several scripts, `running` of them running. */
function manyNote(running: number, w: Strings): string {
  return running > 0 ? w.plural("deleteMany.running", running) : w.t("deleteMany.idle");
}

/** Delete's confirmation, for one script or several: what goes, and that a running script is stopped first. */
export function deleteDialog(entries: readonly Entry[], path: string, a: Pick<DetailActions, "cancelDelete" | "confirmDelete">, w: Strings): ElementNode {
  const names = entries.map((e) => e.name ?? "");
  // Delete stops the script's runs in agents' worktrees too.
  const running = entries.filter((e) => isLive(e.run) || e.worktreeRuns.length > 0).length;
  const name = names[0] ?? "";
  const one = entries.length === 1;
  const note = one ? oneNote(running, w) : manyNote(running, w);
  return el(
    "ui-confirm",
    {
      open: true,
      title: one ? w.t("delete.title", { name }) : w.plural("deleteMany.title", entries.length),
      text: one ? w.t("delete.text", { name, path }) : w.t("deleteMany.text", { names: w.list(names), path }),
      confirmLabel: w.t(running > 0 ? "delete.confirmRunning" : "delete.confirm"),
      cancelLabel: w.t("cancel"),
      tone: "danger",
    },
    [el("ui-text", { size: "small", emphasis: "low" }, [note])],
    { confirm: () => a.confirmDelete(), close: () => a.cancelDelete() },
  );
}

/**
 * The selected script's right side above what Run or History holds: the header, then `notes`
 * (what the tab says of a failed action), the tabs and a failure.
 */
export function detail(s: DetailState, a: DetailActions, w: Strings, now: number, notes: ElementNode[] = []): ElementNode {
  const shown = shownOf(s.entry);
  const run = loggedRun(s);
  const warn = (text: string) => el("ui-text", { size: "small", tone: "warning" }, [text]);
  const elsewhere = worktreeRunsView(s.entry, s, a, w);
  const failed = run?.state === "failed" ? failure(s, a, w) : null;
  const body: Child[] = [
    ...noteView(s, a, w),
    ...(elsewhere ? [elsewhere] : []),
    ...(s.runsProblem ? [warn(w.t("runsProblem", { reason: s.runsProblem }))] : []),
    ...(shown === "invalid" ? [] : [viewTabs(s, a, w)]),
    ...(failed ? [failed] : []),
    ...(run && s.logProblem ? [warn(s.logProblem)] : []),
  ];
  return el("ui-stack", { gap: 0 }, [head(s, a, w, now), ...notes, ...(body.length > 0 ? [el("ui-stack", { gap: 3, pad: 4 }, body)] : [])]);
}
