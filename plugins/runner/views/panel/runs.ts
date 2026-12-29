// The Runner's Dashboard panel Runs (`dashboard.panel` `runs`, `runner.runs`; wiki: Runner plugin ›
// The Dashboard panel, mockup runner-plugin#dashboard). The Dashboard hosts it in a `ui-slot`, in
// its own worker: it draws only its content, never a frame or a heading.
//
// - **Read-only.** Its entry is not `actsForPerson` (Quick start, quickstart.ts, is), so there is
//   no Start, Stop or Restart:
//   a run's name is a link to it in the Runner tab, `runner?script=<name>&run=<id>`, which
//   shows a live run in Run and an ended one in History. **Open Runner** opens the tab. Links:
//   they work in a viewer too. A hosted view's `navigate { route }` is also followed now (as a
//   pane's: a route only, never a `path` or `query`; RemoteHostedSlot): Enter or a double-click
//   on a row goes to its link's route that way.
// - **Never asks the core.** A lent view's calls may not ask the core for its runs (the host
//   answers `run.list` only for an agent's call or a view acting for the person), so the panel
//   calls `runs`, which answers from what the plugin's timer last read of the core's runs (a
//   stopping run as stopping, with its pid) and from the stored history.
// - **Cheap.** One `runs` call gives every run (runsModel.ts); no log is read. It is read again
//   on `scripts.changed`, `history.changed`
//   (a run started or its record changed) and `run.ended`, once a minute while shown, and when
//   shown again; a live run's length is a `ui-time` the shell keeps counting, so nothing redraws for it.
// - Of the context (`instance`, `dashboard`, `columns`, `rows`, `config`) only `columns` is read:
//   a one-column panel in a compact box leaves the durations out (runsModel.ts `narrow`). The
//   panel has no setting, and its list scrolls in whatever height the frame gives it.
// Bundled into dist/panels/runs.js by `pnpm build`.

import {
  ROOT_ID, ReadTeller, call, el, insert, navigate, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send, workspaceLink,
  type ElementNode,
} from "@papote/plugin/view";
import { message } from "../errors.ts";
import { TOAST, again, notLoaded } from "../failures.ts";
import { HISTORY_CHANGED, RUN_ENDED } from "../logModel.ts";
import { asHistory, type PastRun } from "../historyModel.ts";
import { strings, type Strings } from "../strings.ts";
import { columnsOf, narrow, panelRows, type PanelRow } from "./runsModel.ts";

/** How often the runs are read again while the panel is shown, in case an event was missed. */
const READ_MS = 60_000;

let w: Strings = strings("en");
let size = "regular";
let columns = 2;
/** Whether the runs were read once. */
let read = false;
let runs: PastRun[] = [];
/** The last read failed with no runs read before: their place says they are not loaded. */
let unread = false;
/** The read under way was asked by the person (Retry): its failure is told again. */
let asked = false;
const runsRead = new ReadTeller(TOAST.runs);
let drawn: string | null = null;

/**
 * A run's row: its script's name, the link to the run; its state as a badge with the state's
 * icon, as the Runner tab's list draws it; and its duration at the end.
 */
function row(r: PanelRow): ElementNode {
  const lead = [
    el("ui-link", { href: r.href }, [r.script]),
    // A run in an agent's worktree is told from the workspace's run of the script by its folder.
    ...(r.worktree === null ? [] : [el("ui-badge", { icon: "git-branch" }, [w.t("worktree.mark", { folder: r.worktree })])]),
    el("ui-status", { state: r.state }, [r.text]),
  ];
  if (narrow(columns, size)) return el("ui-list-item", { key: r.href }, lead);
  const length = r.startedAt === null ? r.duration : el("ui-time", { at: r.startedAt, mode: "duration", precision: "minute" });
  return el("ui-list-item", { key: r.href }, [...lead, el("ui-text", { size: "small", emphasis: "low" }, [length])]);
}

/**
 * The runs, one row each: an item list, whose row holds a link and several parts. Enter or a
 * double-click on a row (`activate`) opens what its link opens: the run of one of `rows`, never an
 * address taken from the event.
 */
function list(rows: PanelRow[]): ElementNode {
  const open = ({ key }: { key: string }): void => {
    const r = rows.find((x) => x.href === key);
    if (r) navigate(r.href);
  };
  return el("ui-item-list", { label: w.t("panel.runs") }, rows.map(row), { activate: open });
}

/** What the panel shows: the runs under the link to the tab, or one state: not loaded, reading, or none yet. */
function body(rows: PanelRow[]): ElementNode[] {
  const tab = workspaceLink(["runner"]);
  if (unread) return [notLoaded(w, "runsNotLoaded", retry)];
  if (!read) return [el("ui-empty", { title: w.t("panel.reading") }, [el("ui-spinner", {})])];
  // The empty state's one action opens the tab: no second link above it.
  if (rows.length === 0) {
    return [el("ui-empty", { title: w.t("panel.emptyTitle"), text: w.t("panel.emptyText"), icon: "play" }, [
      el("ui-button", { tone: "primary", icon: "play" }, [w.t("panel.open")], { press: () => navigate(tab) }),
    ])];
  }
  return [el("ui-row", { justify: "end" }, [el("ui-link", { href: tab }, [w.t("panel.open")])]), list(rows)];
}

/** Draws the panel again when what it shows changed. */
function draw(): void {
  const rows = panelRows(runs, w, Date.now(), narrow(columns, size));
  const sig = JSON.stringify([w.locale, narrow(columns, size), unread, read, rows]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  records.push(insert(ROOT_ID, 0, el("ui-stack", { gap: 1 }, body(rows))));
  send(...records);
}

/** A read ended: a failure is a toast with Retry, once for the same failure; the runs read before stay. */
function ended(failure: string | null): void {
  runsRead.end(failure === null ? null : w.t("runsProblem", { reason: failure }), asked, again(w, retry));
  asked = false;
  unread = failure !== null && !read;
  draw();
}

/**
 * Reads the runs on a timer, while the panel is shown; a read asked while one is under way runs
 * once it ends, and the poller reads again when the panel is shown again.
 */
const poll = poller<unknown>({
  read: () => call("runs"),
  onAnswer: (answer) => {
    // Read as History reads runs: a run keeps `endedOnRestart`.
    const got = asHistory(answer);
    if (got) {
      read = true;
      runs = got;
    }
    ended(got ? null : w.t("panel.badAnswer"));
  },
  onError: (e) => ended(message(e)),
  everyMs: READ_MS,
});

/** Reads the runs now. */
function load(): void {
  poll.refresh();
}

/** Retry: the person asks for the read. */
function retry(): void {
  asked = true;
  load();
}

onInit((context, init) => {
  w = strings(init.locale);
  size = init.size;
  columns = columnsOf(context);
  draw();
  poll.start();
});

onContext((context) => {
  columns = columnsOf(context);
  draw();
});

onEnvironmentChange((environment) => {
  w = strings(environment.locale);
  size = environment.size;
  draw();
});

for (const name of ["scripts.changed", HISTORY_CHANGED, RUN_ENDED]) {
  onViewEvent(name, () => {
    load();
  });
}

onDispose(() => {
  poll.stop();
});
