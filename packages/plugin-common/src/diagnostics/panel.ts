// The Diagnostics panel for the Dashboard (`dashboard.panel` `diagnostics`): the language server's
// state, its error and warning counts for the files it has looked at, and its first problems,
// errors first, each opening its file at its line in the Files tab. The Dashboard hosts it in a
// `ui-slot`, in its own worker: it draws only its content, never a frame or a heading.
//
// - **Never starts the server by being shown.** `diagnosticsPanel` answers from what the backend
//   saw of the server, without asking it (the shared backend crate's `watch`); only **Start**
//   starts it.
// - **Read when shown and on the server's own updates**: the backend sends `diagnostics.changed`,
//   with the same answer as data, when the server publishes diagnostics or its state changes (at
//   most once a second). A read every 30 s while shown catches an event missed.
// - Of the context (`instance`, `dashboard`, `columns`, `rows`, `config`) nothing is read: the
//   panel has no setting. In a compact size the files' count is left out.
// Shared by the Rust and the TypeScript plugins: the server's name and what it does while busy
// come in the backend's answer. Each plugin's `views/diagnostics.ts` calls `diagnosticsPanel()`,
// bundled into its dist/panels/diagnostics.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, navigate, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send, settingsRoute,
  type ElementNode, type Poller,
} from "@papote/plugin/view";
import { asAnswer, problemHref, problemKey, stateLook, type PanelAnswer, type Problem } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** How often the panel reads again while shown, in case an event was missed. */
const READ_MS = 30_000;
/** The event the backend sends when the answer changed. */
const CHANGED = "diagnostics.changed";

let w: Strings = strings("en");
let compact = false;
let answer: PanelAnswer | null = null;
let problem: string | null = null;
let starting = false;
let drawn: string | null = null;
/** Made by {@link diagnosticsPanel}, once the view runs: it registers a visibility handler. */
let poll: Poller;

/** A failed call's words: the backend's own message when it gave one. */
function reasonOf(e: unknown): string {
  if (typeof e === "object" && e !== null) {
    const data = (e as { data?: unknown }).data;
    if (typeof data === "object" && data !== null && typeof (data as { message?: unknown }).message === "string") return (data as { message: string }).message;
    if (typeof (e as { message?: unknown }).message === "string") return (e as { message: string }).message;
  }
  return String(e);
}

/** Takes an answer, or says it could not be read. */
function take(value: unknown): void {
  const read = asAnswer(value);
  if (read) {
    answer = read;
    problem = null;
  } else problem = w.t("readFailed", { reason: w.t("unreadable") });
}

/** The line at the top: the server's state, and its counts while it runs. */
function header(a: PanelAnswer): ElementNode {
  const look = stateLook(a.state);
  const parts: ElementNode[] = [el("ui-status", { state: look.state, ...(a.state === "busy" && a.busy !== "" ? { detail: a.busy } : {}) }, [w.t(look.words)])];
  if (a.state === "running" || a.state === "busy") {
    parts.push(
      el("ui-badge", { tone: a.errors > 0 ? "danger" : "neutral", icon: "circle-alert" }, [w.plural("errors", a.errors)]),
      el("ui-badge", { tone: a.warnings > 0 ? "warning" : "neutral", icon: "triangle-alert" }, [w.plural("warnings", a.warnings)]),
    );
    if (!compact && a.files > 0) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.plural("files", a.files)]));
  }
  return el("ui-row", { gap: 2, wrap: true, align: "center" }, parts);
}

/** One problem: its severity, its place (a link to it), and its message. */
function row(p: Problem, index: number): ElementNode {
  const href = problemHref(p);
  const at = w.t("at", { path: p.path, line: p.line });
  return el("ui-list-item", { key: problemKey(p, index), label: p.message }, [
    el("ui-status", { state: p.severity === "error" ? "error" : "warning" }, [w.t(p.severity === "error" ? "severity.error" : "severity.warning")]),
    href === null ? el("ui-text", { size: "small" }, [at]) : el("ui-link", { href }, [at]),
  ]);
}

/** The problems, errors first; Enter or a double-click opens one too. */
function list(a: PanelAnswer): ElementNode {
  const shown = a.problems;
  const items = el("ui-item-list", { label: w.t("problems"), density: "compact" }, shown.map((p, i) => row(p, i)), {
    activate: ({ key }) => {
      const index = shown.findIndex((p, i) => problemKey(p, i) === key);
      const p = shown[index];
      const href = p ? problemHref(p) : null;
      if (href !== null) navigate(href);
    },
  });
  const total = a.errors + a.warnings;
  if (total <= shown.length) return items;
  return el("ui-stack", { gap: 1 }, [items, el("ui-text", { size: "small", emphasis: "low" }, [w.t("more", { shown: shown.length, total })])]);
}

/** A button to the plugin's settings, when the shell gives its address. */
function settingsButton(): ElementNode[] {
  const route = settingsRoute();
  if (route === null) return [];
  return [el("ui-button", { emphasis: "low" }, [w.t("settings")], { press: () => { navigate(route); } })];
}

/** What the panel shows under its header. */
function body(a: PanelAnswer): ElementNode | null {
  const server = a.server;
  switch (a.state) {
    case "notRunning":
      return el("ui-empty", { title: w.t("notRunning.title", { server }), text: w.t("notRunning.text"), icon: "plug" }, [
        el("ui-button", { tone: "primary", disabled: starting }, [w.t(starting ? "starting" : "start", { server })], { press: start }),
      ]);
    case "missing":
      return el("ui-empty", { title: w.t("missing.title", { server }), ...(a.reason === null ? {} : { text: a.reason }), icon: "package" }, [
        el("ui-button", { disabled: starting }, [w.t(starting ? "starting" : "tryAgain", { server })], { press: start }),
        ...settingsButton(),
      ]);
    case "failed":
      return el("ui-error-state", { title: w.t("failed.title", { server }), ...(a.reason === null ? {} : { text: a.reason }), retryLabel: w.t("tryAgain") }, settingsButton(), { retry: start });
    case "running":
    case "busy":
      if (a.problems.length > 0) return list(a);
      return el("ui-empty", { title: w.t("none.title"), text: a.state === "busy" ? w.t("none.busy", { server, busy: a.busy }) : w.t("none.text", { server }), icon: "circle-check" });
  }
}

/** Draws the panel again when what it shows changed. */
function draw(): void {
  const sig = JSON.stringify([w.locale, compact, answer, problem, starting]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  const parts: ElementNode[] = [];
  if (problem !== null) {
    parts.push(el("ui-error-state", { title: problem, retryLabel: w.t("tryAgain") }, [], { retry: () => { poll.refresh(); } }));
  } else if (answer === null) {
    parts.push(el("ui-empty", { title: w.t("reading") }, [el("ui-spinner", {})]));
  } else {
    parts.push(header(answer));
    const below = body(answer);
    if (below) parts.push(below);
    if (answer.health !== null && (answer.state === "running" || answer.state === "busy")) {
      parts.push(el("ui-text", { size: "small", tone: "warning" }, [answer.health]));
    }
  }
  records.push(insert(ROOT_ID, 0, el("ui-stack", { gap: 2 }, parts)));
  send(...records);
}

/** Starts the server, then shows what came of it. */
function start(): void {
  if (starting) return;
  starting = true;
  draw();
  call("startServer").then(
    (value) => { take(value); },
    (e: unknown) => { problem = w.t("readFailed", { reason: reasonOf(e) }); },
  ).finally(() => {
    starting = false;
    draw();
  });
}

/** Runs the panel in this view: call it once, from the panel's entry module. */
export function diagnosticsPanel(): void {
  // Reads on a timer while shown, and at once when shown again.
  poll = poller<unknown>({
    read: () => call("diagnosticsPanel"),
    onAnswer: (value) => {
      take(value);
      draw();
    },
    onError: (e) => {
      problem = w.t("readFailed", { reason: reasonOf(e) });
      draw();
    },
    everyMs: READ_MS,
  });

  onInit((_context, init) => {
    w = strings(init.locale);
    compact = init.size === "compact";
    draw();
    poll.start();
  });

  onEnvironmentChange((environment) => {
    w = strings(environment.locale);
    compact = environment.size === "compact";
    draw();
  });

  // The event carries the answer: no call needed, unless it cannot be read.
  onViewEvent(CHANGED, (data) => {
    if (asAnswer(data) === null) {
      poll.refresh();
      return;
    }
    take(data);
    draw();
  });

  onDispose(() => {
    poll.stop();
  });
}
