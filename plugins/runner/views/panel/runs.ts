// The Runner's Dashboard panel Runs (`dashboard.panel` `runs`, `runner.runs`; wiki: Runner plugin ›
// The Dashboard panel, mockup runner-plugin#dashboard). The Dashboard hosts it in a `ui-slot`, in
// its own worker: it draws only its content, never a frame or a heading.
//
// - **Read-only.** A lent view is never `actsForPerson`, so there is no Start, Stop or Restart:
//   a run's name is a link to it in the Runner tab, `runner?script=<name>&run=<id>`, which
//   shows a live run in Run and an ended one in History. **Open Runner** opens the tab. Links,
//   not `navigate`: the shell does not listen to a hosted view's `navigate` (wiki: Remote
//   rendering, "a viewer and a card are not listened to"; RemoteHostedSlot passes no handler).
// - **Cheap.** One `scripts` call gives every run, the core's and the stored history's
//   (runsModel.ts); no log is read. It is read again on `scripts.changed`, `history.changed`
//   (a run started or its record changed) and `run.ended`, once a minute while shown, and when
//   shown again; the durations are redrawn every 30 s without a call.
// - Of the context (`instance`, `dashboard`, `columns`, `rows`, `config`) only `columns` is read:
//   a one-column panel in a compact box leaves the durations out (runsModel.ts `narrow`). The
//   panel has no setting, and its list scrolls in whatever height the frame gives it.
// Bundled into dist/panels/runs.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, onVisibilityChange, remove, send, workspaceLink,
  type ElementNode,
} from "@papote/plugin/view";
import { message } from "../errors.ts";
import { HISTORY_CHANGED, RUN_ENDED } from "../logModel.ts";
import { asHistory, type PastRun } from "../historyModel.ts";
import { asListing, type Listing } from "../model.ts";
import { strings, type Strings } from "../strings.ts";
import { columnsOf, narrow, panelRows, type PanelRow } from "./runsModel.ts";

/** How often the runs are read again while the panel is shown, in case an event was missed. */
const READ_MS = 60_000;
/** How often the durations are redrawn. */
const TICK_MS = 30_000;

let w: Strings = strings("en");
let size = "regular";
let columns = 2;
let visible = true;
let listing: Listing | null = null;
let runs: PastRun[] = [];
let problem: string | null = null;
/** A read under way, and whether another was asked meanwhile. */
let reading = false;
let again = false;
let drawn: string | null = null;
let readTimer: ReturnType<typeof setTimeout> | null = null;
let tickTimer: ReturnType<typeof setInterval> | null = null;

/**
 * A run's row: its script's name, the link to the run; its state as a badge with the state's
 * icon, as the Runner tab's list draws it; and its duration at the end.
 */
function row(r: PanelRow): ElementNode {
  const lead = el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-text", { emphasis: "high" }, [el("ui-link", { href: r.href }, [r.script])]),
    el("ui-badge", { icon: r.icon, tone: r.tone }, [r.text]),
  ]);
  if (narrow(columns, size)) return lead;
  return el("ui-row", { gap: 2, align: "center", justify: "between" }, [lead, el("ui-text", { size: "small", emphasis: "low" }, [r.duration])]);
}

/**
 * The runs, one row each. Not a `ui-list`: a list's row holds no link, a hosted view's
 * `navigate` is not followed, and outside a tab a list keeps a small height of its own and
 * scrolls inside the panel. The frame scrolls this stack instead.
 */
function list(rows: PanelRow[]): ElementNode {
  return el("ui-stack", { gap: 1 }, rows.map(row));
}

/** What the panel shows under its link: the runs, or why there are none. */
function body(rows: PanelRow[]): ElementNode {
  if (problem !== null) {
    return el("ui-stack", { gap: 2, align: "start" }, [
      el("ui-text", { size: "small", tone: "danger" }, [w.t("panel.problem", { reason: problem })]),
      el("ui-button", { size: "small", emphasis: "low" }, [w.t("tryAgain")], { press: () => void load() }),
    ]);
  }
  if (!listing) return el("ui-empty", { title: w.t("panel.reading") }, [el("ui-spinner", { label: w.t("panel.reading") })]);
  if (rows.length === 0) {
    const runsProblem = listing.runsProblem;
    if (runsProblem !== null) return el("ui-text", { size: "small", tone: "danger" }, [w.t("panel.problem", { reason: runsProblem })]);
    return el("ui-empty", { title: w.t("panel.emptyTitle"), text: w.t("panel.emptyText"), icon: "play" });
  }
  return list(rows);
}

/** Draws the panel again when what it shows changed. */
function draw(): void {
  const rows = panelRows(runs, w, Date.now(), narrow(columns, size));
  const sig = JSON.stringify([w.locale, narrow(columns, size), problem, listing === null, listing?.runsProblem ?? null, rows]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  const root = el("ui-stack", { gap: 1 }, [
    el("ui-row", { justify: "end" }, [el("ui-link", { href: workspaceLink(["runner"]) }, [w.t("panel.open")])]),
    body(rows),
  ]);
  records.push(insert(ROOT_ID, 0, root));
  send(...records);
}

/** Reads the runs; a read asked while one is under way runs once it ends. */
async function load(): Promise<void> {
  if (reading) {
    again = true;
    return;
  }
  reading = true;
  try {
    const answer = await call("scripts");
    const read = asListing(answer);
    if (read) {
      listing = read;
      // The same runs again, read as History reads them: a run keeps `endedOnRestart`.
      runs = asHistory(answer) ?? [];
      problem = null;
    } else problem = w.t("panel.badAnswer");
  } catch (e) {
    problem = message(e);
  } finally {
    reading = false;
  }
  draw();
  schedule();
  if (again) {
    again = false;
    await load();
  }
}

/** The next read, while the panel is shown. */
function schedule(): void {
  if (readTimer !== null) clearTimeout(readTimer);
  readTimer = visible ? setTimeout(() => void load(), READ_MS) : null;
}

function tick(on: boolean): void {
  if (tickTimer !== null) clearInterval(tickTimer);
  tickTimer = on ? setInterval(draw, TICK_MS) : null;
}

onInit(async (context, init) => {
  w = strings(init.locale);
  size = init.size;
  columns = columnsOf(context);
  draw();
  tick(true);
  await load();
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
    if (visible) void load();
  });
}

onVisibilityChange((shown) => {
  visible = shown;
  tick(shown);
  if (shown) void load();
  else schedule();
});

onDispose(() => {
  visible = false;
  tick(false);
  schedule();
});
