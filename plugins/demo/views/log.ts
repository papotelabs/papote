// The Log tab's view: a `ui-page-header` (the title, what the tab shows, the log's state as
// `ui-page-meta` facts, and the actions that fill the log in its `ui-page-toolbar`) over a `ui-log`,
// both ways a log takes lines (wiki: Log widget, "How lines arrive"), and its stage L2 tools (find,
// filter, levels, wrap, time, follow, copy, links). An action's state (disabled while it runs, Start
// or Stop) is its toolbar item's: the view sends the items again when it changes.
// - **append**: Generate plays a fake build (logBuild.ts) through `logAppender`, which gathers what
//   the view writes and sends it as a few `append` commands, never one message per line.
// - **feed**: the node names the backend's notice `log.feed`; the shell hands that notice's lines
//   straight to the widget, and this worker never sees them. The ticker is a timer the backend
//   holds (`log.ticker.start`, one line each 100 ms on its own clock), so it keeps feeding the log
//   while this tab is hidden and this worker stopped; Send asks for 100,000 lines at once, the most
//   a log may hold, so a log under a lower Settings cap shows its oldest lines dropped.
// The ticker's state is the backend's: this view asks for it when it starts, hears `log.ticker`
// when it changes, and says start or stop, never "toggle". A backend started again (a timeout,
// Reload, the idle stop) has lost its timer and says so, so the button never shows a dead ticker
// as running for long, and a Stop to a ticker already gone does no harm.
// The lines live in the shell's log store, keyed by the `log` id: the view holds none, and a page
// built again (a new language, the tab shown again) finds them. Clear is the view's own button:
// the widget has no destructive control (on an empty log it does nothing). A path link is the
// view's to open: it `navigate`s to Files at the line (logLinks.ts).
// The header says in one line what the tab is for a person; this comment holds the how. Its facts
// say only what matters now (scrolled back, lines dropped, a filter on); a failed call and a
// command the widget refused are danger toasts, never text in the layout.
// Bundled into dist/views/log.js by `pnpm build` (plugin.json names that file).

import {
  LOG_LINES, ROOT_ID, call, command, el, fail, insert, logAppender, navigate, onDispose, onEnvironmentChange, onInit, onViewEvent, remove,
  send, setProp, setText, text, type LogAppender, type LogToolbarControl, type MutationRecord, type ToolbarItem,
} from "@papote/plugin/view";
import { FEED, TICKER, type TickerState } from "../shared/types.ts";
import { isFlood, isLogLink, isTickerState } from "./checks.ts";
import { buildSteps } from "./logBuild.ts";
import { linkOutcome, type LinkOutcome } from "./logLinks.ts";
import { reason } from "./reason.ts";
import { strings, type Strings } from "./strings.ts";

/** The log's id in the shell's store; the backend echoes it in each `log.feed` notice. */
export const LOG_ID = "demo-build";
/** Lines this log asks to hold: the most there is; the shell clamps it to the person's setting. */
export const MAX_LINES = LOG_LINES.max;
/** Lines one Send asks the backend for. */
export const FLOOD_COUNT = LOG_LINES.max;
/** The folder relative paths in the lines are read from: the fake build runs in the plugin's. */
export const LOG_CWD = "plugins/demo";
/** Every control of the widget's toolbar. */
export const TOOLBAR: LogToolbarControl[] = ["find", "filter", "levels", "wrap", "time", "follow", "copy"];
/** The toast of this tab's failures: a new one replaces the last. */
const TOAST_ID = "demo-log";

let s: Strings = strings("en");
let compact = false;
let page: ReturnType<typeof build> | null = null;
/** The ticker as the backend last said; null before it answered. */
let ticker: TickerState | null = null;
let tickerBusy = false;
let builds = 0;
/** A build plays: a page built meanwhile draws its Generate button disabled. */
let generating = false;
let dropped = 0;

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

/** The page, in the current words, and the nodes that change after it is drawn. */
function build() {
  // Following the newest line is the usual state: only scrolling back is said.
  const followState = text("");
  const note = text("");
  const filterNote = text("");
  const floodNote = text("");
  const tickNote = text("");
  const linkText = text("");
  const actions: Record<string, () => unknown> = { generate, tick: toggleTicker, flood, clear };
  const toolbar = el("ui-page-toolbar", { label: s.t("logActions"), overflowLabel: s.t("moreActions"), items: toolbarItems({ flooding: false }) }, [], {
    press: ({ key }) => void actions[key]?.(),
  });
  const log = el("ui-log", {
    log: LOG_ID, label: s.t("logLabel"), feed: FEED, timestamps: "time", maxLines: MAX_LINES, cwd: LOG_CWD,
    toolbar: TOOLBAR, lineNumbers: !compact, placeholder: s.t("logPlaceholder"),
  }, [], {
    follow: ({ on }) => send(setText(followState, on ? "" : s.t("scrolledBack"))),
    dropped: ({ count }) => {
      dropped += count;
      send(setText(note, s.plural("dropped", dropped)));
    },
    cleared: () => {
      dropped = 0;
      send(setText(note, ""));
    },
    filter: ({ text: words, levels, shown, held }) => {
      const on = words !== "" || levels.length > 0;
      send(setText(filterNote, on ? s.t("filterShown", { shown, held }) : ""));
    },
    link: (event) => {
      if (isLogLink(event)) showLink(linkOutcome(event));
    },
    error: ({ code, message }) => void fail(s.t("logRefused", { code, message }), { id: TOAST_ID }),
  });
  // The page header: the title, what the tab is, the log's state as facts (`ui-page-meta`), and
  // the actions in a `ui-page-toolbar`, which fold into ⋯ when narrow.
  const header = el("ui-page-header", { title: s.t("logTitle"), icon: "square-terminal", meta: s.t("logIntro") }, [
    el("ui-page-meta", {}, [
      el("ui-text", {}, [followState, " ", filterNote, " ", floodNote, " ", note, " ", tickNote]),
      el("ui-text", {}, [linkText]),
    ]),
    toolbar,
  ]);
  const root = el("ui-stack", { gap: 0 }, [header, log]);
  /** Lines the view writes go through here: at most one `append` each 50 ms. */
  const appender: LogAppender = logAppender(log);
  return { root, log, appender, note, floodNote, tickNote, linkText, toolbar, flooding: false };
}

/** The header's actions as the state has them: Generate while no build plays, Start or Stop as the backend says the ticker is. */
function toolbarItems(p: { flooding: boolean }): ToolbarItem[] {
  const on = ticker?.on === true;
  const off = (busy: boolean) => (busy ? { disabled: true } : {});
  return [
    { key: "generate", label: s.t("generate"), icon: "wrench", tone: "primary", ...off(generating) },
    { key: "tick", label: s.t(on ? "tickerStop" : "tickerStart"), icon: on ? "square" : "play", show: "auto", ...off(tickerBusy) },
    { key: "flood", label: s.t("flood", { count: FLOOD_COUNT }), icon: "arrow-down-to-line", show: "auto", ...off(p.flooding) },
    { key: "clear", label: s.t("clear"), icon: "trash-2", show: "auto" },
  ];
}

/** The header's actions drawn again on the page shown. */
function toolbarRecords(): MutationRecord[] {
  return page ? [setProp(page.toolbar, "items", toolbarItems(page))] : [];
}

/** Builds the page in the current words and puts it in place of the one shown, if any. */
function drawPage(): MutationRecord[] {
  page?.appender.flush();
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root));
  return out;
}

/** Tells a failed call in a toast: a later one replaces it. */
function failed(error: unknown): void {
  fail(s.t("backendFailed", { reason: reason(error) }), { id: TOAST_ID });
}

/** Says what a link the person activated came to; a workspace file is opened in Files at its line. */
function showLink(outcome: LinkOutcome): void {
  const p = page;
  if (!p) return;
  let said: string;
  if (outcome.kind === "url") said = s.t("linkUrl", { href: outcome.href });
  else if (outcome.kind === "absolute") said = s.t("linkAbsolute", { path: outcome.path });
  else if (outcome.kind === "outside") said = s.t("linkOutside", { path: outcome.path });
  else {
    navigate(outcome.href);
    said = outcome.line !== undefined ? s.t("linkOpenedAt", { path: outcome.path, line: outcome.line }) : s.t("linkOpened", { path: outcome.path });
  }
  send(setText(p.linkText, said));
}

/**
 * Plays a fake build into the log, from this view: a divider first when the log is not new. The
 * page may be built again while it plays (a new language): each step reads the page shown then,
 * never one it kept, and `generating` keeps a new page's button disabled until the build ends.
 */
async function generate(): Promise<void> {
  if (!page || generating) return;
  generating = true;
  builds += 1;
  const run = builds;
  send(...toolbarRecords());
  if (run > 1) {
    page.appender.flush();
    const time = new Intl.DateTimeFormat(s.locale, { timeStyle: "medium" }).format(Date.now());
    command(page.log, "divider", { label: s.t("buildDivider", { run, time }) });
  }
  try {
    for (const step of buildSteps(run)) {
      if (step.kind === "wait") await sleep(step.ms);
      else if (step.kind === "lines") page?.appender.lines(step.lines.map((line) => ({ ...line, ts: Date.now() })));
      else page?.appender.write(step.text, step.stream ? { stream: step.stream, ts: Date.now() } : { ts: Date.now() });
    }
  } finally {
    generating = false;
    page?.appender.flush();
    send(...toolbarRecords());
  }
}

/** Takes the backend's word on the ticker and shows it: Stop while the backend says it runs. */
function setTicker(state: TickerState): void {
  ticker = state;
  send(...toolbarRecords());
}

/** Starts the backend's ticker, or stops it, by what the action shows. */
async function toggleTicker(): Promise<void> {
  if (tickerBusy) return;
  const start = ticker?.on !== true;
  tickerBusy = true;
  send(...toolbarRecords());
  if (page) send(setText(page.tickNote, ""));
  try {
    const answer = await call<unknown>(start ? "log.ticker.start" : "log.ticker.stop", start ? { log: LOG_ID } : {});
    if (!isTickerState(answer)) throw new Error(s.t("backendOther"));
    tickerBusy = false;
    setTicker(answer);
  } catch (error) {
    tickerBusy = false;
    send(...toolbarRecords());
    failed(error);
  }
}

/** Asks the backend whether its ticker runs: it may have kept on while the tab was away. */
async function readTicker(): Promise<void> {
  try {
    const answer = await call<unknown>("log.ticker.state");
    if (!isTickerState(answer)) throw new Error(s.t("backendOther"));
    setTicker(answer);
    if (answer.on && page) send(setText(page.tickNote, s.t("tickerRunning", { line: answer.line })));
  } catch (error) {
    failed(error);
  }
}

/** Asks the backend for {@link FLOOD_COUNT} lines at once; Send is disabled on its page until it answers. */
async function flood(): Promise<void> {
  const p = page;
  if (!p) return;
  p.flooding = true;
  send(...toolbarRecords());
  try {
    const answer = await call<unknown>("log.flood", { log: LOG_ID, count: FLOOD_COUNT });
    if (!isFlood(answer)) throw new Error(s.t("backendOther"));
    // The page may have been built again during the call: its nodes are gone, so write only to the page shown.
    if (page === p) send(setText(p.floodNote, s.t("floodSent", { lines: answer.lines, notices: answer.notices })));
  } catch (error) {
    failed(error);
  } finally {
    p.flooding = false;
    if (page === p) send(...toolbarRecords());
  }
}

/** Empties the log: the widget answers `cleared`, which resets the notes. */
function clear(): void {
  if (!page) return;
  page.appender.flush();
  command(page.log, "clear");
}

// A narrow slot drops the line numbers, so the text keeps the room; a new language builds the page
// again, the log keeping its lines in the shell's store.
onEnvironmentChange(({ size, locale }, changed) => {
  const next = size === "compact";
  if (changed.includes("locale")) {
    s = strings(locale);
    compact = next;
    send(...drawPage());
  } else if (next !== compact && page) {
    compact = next;
    send(setProp(page.log, "lineNumbers", !compact));
  }
});

// Another view (or this one) started or stopped the ticker.
onViewEvent(TICKER, (data) => {
  if (isTickerState(data)) setTicker(data);
});

// The ticker is the backend's: it is not stopped with the view, so it runs on with the tab hidden.
onDispose(() => {
  page?.appender.flush();
});

onInit((_context, init) => {
  s = strings(init.locale);
  compact = init.size === "compact";
  send(...drawPage());
  void readTicker();
});
