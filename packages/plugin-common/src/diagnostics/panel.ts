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
//   panel has no setting. Nothing is left out at a compact size: the header's row wraps instead.
// Shared by the Rust and the TypeScript plugins: the server's name and what it does while busy
// come in the backend's answer. Each plugin's `views/diagnostics.ts` calls `diagnosticsPanel()`,
// bundled into its dist/panels/diagnostics.js by `pnpm build`.

import { sentence } from "@papote/plugin/provider";
import {
  ROOT_ID, ReadTeller, call, el, insert, navigate, notLoadedPage, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send, settingsRoute,
  type Child, type ElementNode, type Poller,
} from "@papote/plugin/view";
import { asAnswer, problemHref, problemKey, stateLook, type PanelAnswer, type Problem } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** How often the panel reads again while shown, in case an event was missed. */
const READ_MS = 30_000;
/** The event the backend sends when the answer changed. */
const CHANGED = "diagnostics.changed";

let w: Strings = strings("en");
let answer: PanelAnswer | null = null;
let problem: string | null = null;
let starting = false;
/** The person asked for the read that runs (Retry, Start): its failure is told even when it is the last one again. */
let asked = false;
let drawn: string | null = null;
/** The plugin's name, for the link to its settings (`pluginNameOf`). */
let pluginName = "";
/** Made by {@link diagnosticsPanel}, once the view runs: it registers a visibility handler. */
let poll: Poller;
/** Tells a failed read in a toast, once and not at each read again. */
const teller = new ReadTeller("diagnostics");

/** A failed call's words: the backend's own message when it gave one. */
function reasonOf(e: unknown): string {
  if (typeof e === "object" && e !== null) {
    const data = (e as { data?: unknown }).data;
    if (typeof data === "object" && data !== null && typeof (data as { message?: unknown }).message === "string") return (data as { message: string }).message;
    if (typeof (e as { message?: unknown }).message === "string") return (e as { message: string }).message;
  }
  return String(e);
}

/**
 * A backend's or a server's text with its `code spans` drawn as code. The text is untrusted:
 * nothing else of Markdown is read (no link, no emphasis), and a backtick that is never closed
 * stays as written.
 */
export function codeSpans(text: string): Child[] {
  const out: Child[] = [];
  let at = 0;
  for (const match of text.matchAll(/`([^`]+)`/g)) {
    if (match.index > at) out.push(text.slice(at, match.index));
    out.push(el("ui-code", {}, [match[1] ?? ""]));
    at = match.index + match[0].length;
  }
  if (at < text.length) out.push(text.slice(at));
  return out;
}

/**
 * A program's permission item (`program:node`, `program:rust-analyzer`): never inside a longer word,
 * and its name ends on a letter or digit, so the punctuation after it (`.`, `,`, `)`) stays text.
 */
const PROGRAM_ITEM = /(?<![\w:-])program:[A-Za-z0-9](?:[\w.+-]*[A-Za-z0-9])?(?![\w:+-])/g;

/** Plain text with its program permission items drawn as code. */
function programItems(text: string): Child[] {
  const out: Child[] = [];
  let at = 0;
  for (const match of text.matchAll(PROGRAM_ITEM)) {
    if (match.index > at) out.push(text.slice(at, match.index));
    out.push(el("ui-code", {}, [match[0]]));
    at = match.index + match[0].length;
  }
  if (at < text.length) out.push(text.slice(at));
  return out;
}

/**
 * The backend's reason for a server that is missing or did not start: its `code spans` as code
 * ({@link codeSpans}), and the permission item it names to grant (`program:node`) as code too, as
 * the other provider panels draw it. The backend's sentence stays plain text for toasts and logs.
 */
export function reasonSpans(text: string): Child[] {
  return codeSpans(text).flatMap((part) => (typeof part === "string" ? programItems(part) : [part]));
}

/** Reads again because the person asked. */
function retry(): void {
  asked = true;
  poll.refresh();
}

/** A read ended: `reason` is why it failed, told in a toast with Retry, or null when it worked. */
function ended(reason: string | null): void {
  problem = reason === null ? null : sentence(w.t("readFailed", { reason }));
  teller.end(problem, asked, { label: w.t("retry"), run: retry });
  asked = false;
}

/** Takes an answer, or says it could not be read. */
function take(value: unknown): void {
  const read = asAnswer(value);
  if (read) answer = read;
  ended(read ? null : w.t("unreadable"));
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
    if (a.files > 0) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.plural("files", a.files)]));
  }
  return el("ui-row", { gap: 2, wrap: true, align: "center" }, parts);
}

/** One problem: its message (its code spans as code), its severity, and its place (a link to it). */
function row(p: Problem, index: number): ElementNode {
  const href = problemHref(p);
  const at = w.t("at", { path: p.path, line: p.line });
  // No `label`, which is plain text: the message is the row's first child, and names the row.
  return el("ui-list-item", { key: problemKey(p, index) }, [
    el("ui-text", {}, codeSpans(p.message)),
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

/** The plugins that share the panel, by id, with their names as the person reads them. */
const NAMES: Readonly<Record<string, string>> = { typescript: "TypeScript", rust: "Rust" };

/** The plugin's name: the one `diagnosticsPanel` was given, else its id's (`NAMES`, else the id with a capital). */
export function pluginNameOf(id: string, given?: string): string {
  if (given !== undefined && given !== "") return given;
  return NAMES[id] ?? `${id.charAt(0).toUpperCase()}${id.slice(1)}`;
}

/**
 * A link to What it may touch on the plugin's settings page, when the shell gives its address,
 * named as the backend's reason names it: "Settings › Plugins › TypeScript".
 */
function settingsLink(): ElementNode[] {
  const route = settingsRoute();
  return route === null ? [] : [el("ui-link", { href: `${route}#plugin-grants` }, [w.t("settings", { plugin: pluginName })])];
}

/** What the panel shows under its header. */
function body(a: PanelAnswer): ElementNode | null {
  const server = a.server;
  switch (a.state) {
    case "notRunning":
      return el("ui-empty", { title: w.t("notRunning.title", { server }), text: w.t("notRunning.text"), icon: "plug", compact: true }, [
        el("ui-button", { tone: "primary", disabled: starting }, [w.t(starting ? "starting" : "start", { server })], { press: start }),
      ]);
    // Not installed and did not start are states with a way out, never failures: no danger tone
    // (wiki: UI guidelines › Patterns). The title says what is; the backend's reason, what to do.
    case "missing":
    case "failed":
      return el("ui-empty", { title: w.t(`${a.state}.title`, { server }), icon: a.state === "missing" ? "package" : "triangle-alert", compact: true }, [
        // At the start, with the compact empty state's words, never centred under them.
        el("ui-stack", { gap: 2, align: "start" }, [
          ...(a.reason === null ? [] : [el("ui-text", { size: "small", emphasis: "low" }, reasonSpans(sentence(a.reason)))]),
          el("ui-row", { gap: 2, wrap: true }, [
            el("ui-button", { disabled: starting }, [w.t(starting ? "starting" : "retry", { server })], { press: start }),
            ...settingsLink(),
          ]),
        ]),
      ]);
    case "running":
    case "busy":
      if (a.problems.length > 0) return list(a);
      return el("ui-empty", { title: w.t("none.title"), text: a.state === "busy" ? w.t("none.busy", { server, busy: a.busy }) : w.t("none.text", { server }), icon: "circle-check", compact: true });
  }
}

/** Draws the panel again when what it shows changed. */
function draw(): void {
  const sig = JSON.stringify([w.locale, answer, problem, starting]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  const parts: ElementNode[] = [];
  if (problem !== null) {
    // The toast told why (`ended`): the panel says what is missing, with Retry.
    parts.push(notLoadedPage(w.t("notLoaded"), { label: w.t("retry"), run: retry }, { compact: true }));
  } else if (answer === null) {
    parts.push(el("ui-empty", { title: w.t("reading"), compact: true }, [el("ui-spinner", {})]));
  } else {
    parts.push(header(answer));
    const below = body(answer);
    if (below) parts.push(below);
    if (answer.health !== null && (answer.state === "running" || answer.state === "busy")) {
      parts.push(el("ui-text", { size: "small", tone: "warning" }, codeSpans(answer.health)));
    }
  }
  records.push(insert(ROOT_ID, 0, el("ui-stack", { gap: 2 }, parts)));
  send(...records);
}

/** Starts the server, then shows what came of it. */
function start(): void {
  if (starting) return;
  starting = true;
  asked = true;
  draw();
  call("startServer").then(
    (value) => { take(value); },
    (e: unknown) => { ended(reasonOf(e)); },
  ).finally(() => {
    starting = false;
    draw();
  });
}

/**
 * Runs the panel in this view: call it once, from the panel's entry module. `pluginName`: the
 * plugin's name as its settings page shows it; left out, its id's (`pluginNameOf`).
 */
export function diagnosticsPanel(options: { pluginName?: string } = {}): void {
  // Reads on a timer while shown, and at once when shown again.
  poll = poller<unknown>({
    read: () => call("diagnosticsPanel"),
    onAnswer: (value) => {
      take(value);
      draw();
    },
    onError: (e) => {
      ended(reasonOf(e));
      draw();
    },
    everyMs: READ_MS,
  });

  onInit((_context, init) => {
    w = strings(init.locale);
    pluginName = pluginNameOf(init.plugin ?? "", options.pluginName);
    draw();
    poll.start();
  });

  onEnvironmentChange((environment) => {
    w = strings(environment.locale);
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
