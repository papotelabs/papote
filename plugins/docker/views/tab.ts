// The Docker tab (wiki: Docker plugin › The tab), run by the shell in a Web Worker. Three views:
// Files (Dockerfiles and compose files, read from disk), Containers (the workspace's, or
// every one on the machine; Start and Stop, Up for a compose file with its run, logs) and
// Connections (which compose services call which, as a graph or a table; a scan adds the links
// seen in the sockets). Engine and container actions run in the backend's background and the tab
// follows them (`actions`); Up asks first, once per file. Prompts: `prompts.ts`; the Connections
// graph, table, node menu and Mermaid dialog: `connections.ts`; the toolbars: `bars.ts`; the log
// pane: `logPane.ts`; the words: `strings.ts`. A failure is a toast (`failures.ts`), never text in
// the layout.
//
// What the person left comes back as left: the page and the container whose log is open are the
// address (`/containers?logs=<id>`); Show every container, the project, Graph or Table and the focus
// are kept (`kept.ts`); the splitter, the scroll boxes and the graph's view are kept by the shell
// (`frame.ts`, which also patches the tree, so a poll never draws them anew).

import { ReadTeller, ask as askBackend, call, el, errorMessage, keptState, navigate, notLoadedPage, onContext, onDispose, onEnvironmentChange, onInit, poller, visible, type Child, type ElementNode, type RetryAction } from "@papote/plugin/view";
import { strings, type Strings } from "./strings.ts";
import { asAction, asActions, asConnections, asContainers, asFiles, asLogLines, asScans, asSettings, asUp, asUps, plain } from "./answers.ts";
import { JobTeller, actionFailure, actionKey, actionWhat, scanFailure, targetOf, tellFailure, toastText, upFailure, upKey, type Failure } from "./failures.ts";
import { confirmStopDialog, confirmUpDialog } from "./prompts.ts";
import { graphView, mermaidDialog, nodeMenuOf, tableView, type GraphOptions } from "./connections.ts";
import { actionRow, containersTable, upRunRow } from "./rows.ts";
import { engineDown, pending, type EngineDown } from "./states.ts";
import { connectionsBar, containersBar, type ConnectionsAction } from "./bars.ts";
import { Frame } from "./frame.ts";
import { keptAll, keptFocus, keptProject, keptShape } from "./kept.ts";
import { logPane } from "./logPane.ts";
import { TABS, addressOf, engineItem, filesPage, header, tabStrip, type Tab } from "./pages.ts";
import {
  mermaid, sharedServices,
  type Action, type Connections, type Container, type Containers, type DockerFiles, type LogLine, type Scan, type Settings, type UpRun,
} from "./model.ts";

let tab: Tab = "containers";
let files: DockerFiles | null = null;
let containers: Containers | null = null;
let ups: UpRun[] = [];
let actions: Action[] = []; // the engine's and the containers' last action, run in the background
let scans: Scan[] = [];
/** The failed jobs this tab told, so each is told once. */
const jobs = new JobTeller();
/** Whether each page's last read failed, and its toast. */
const PAGES: Record<Tab, { failed: boolean; teller: ReadTeller }> = {
  files: { failed: false, teller: new ReadTeller("docker-read-files") },
  containers: { failed: false, teller: new ReadTeller("docker-read-containers") },
  connections: { failed: false, teller: new ReadTeller("docker-read-connections") },
};
let w: Strings = strings("en");
/** The compose file whose Up waits for the person's yes, and those already confirmed (this tab's life). */
let confirmUp: string | null = null;
const upConfirmed = new Set<string>();
const ACTION_SHOWN_S = 60; // how long an ended action stays on screen
let connections: Connections | null = null;
let project: string | null = null;
let settings: Settings = { refreshSeconds: 10, scanSeconds: 20, sharedCallers: 6, logLines: 200 };
let all = false;
let logsOf: Container | null = null;
/** The container whose log the address names, until the containers are read: null closes the pane. */
let askedLogs: string | null | undefined;
let logLines: LogLine[] | null = null;
let logFailed = false;
let busy = false;
let mermaidOpen = false;
let confirmStop = false;
let shape: "graph" | "table" = "graph";
let focus: string | null = null;
/** The graph node whose right-click menu is open, and where. */
let nodeMenu: { service: string; at: { x: number; y: number } } | null = null;
/** Until when the tab follows the engine every two seconds, and which state it waits for. */
let engineUntil = 0;
let engineOn = true;
/** Read again (or Retry) was pressed: the read under way asks the engine whatever the backend keeps of its last answer, and tells a failure again. */
let fresh = false;
const frame = new Frame();

/** What a read of the engine adds to its call: `fresh` on Read again and while an engine start or stop is followed. */
const asking = (): { fresh?: true } => (fresh || engineUntil > Date.now() ? { fresh: true } : {});

const message = errorMessage;
const retry = (): RetryAction => ({ label: w.t("retry"), run: () => void refresh(true) });
const actionTarget = (a: Pick<Action, "ids">): string => targetOf(a.ids, containers?.state === "available" ? containers.containers : []);

/** Runs `work` with the tab busy (its buttons off), drawn before and after. */
async function working<T>(work: () => Promise<T>): Promise<T> {
  busy = true;
  render();
  try {
    return await work();
  } finally {
    busy = false;
    render();
  }
}

/** Starts a job (Up, Start, Stop, the engine's, a scan, its Stop); refused, it is told now as `failure`.
 * Answers whether it started: one that fails later is told by the bell, or the reads of the jobs (`failures.ts`). */
async function launch(failure: Failure, work: () => Promise<unknown>): Promise<boolean> {
  return working(async () => {
    try {
      await work();
      return true;
    } catch (e) {
      tellFailure(failure, message(e));
      return false;
    }
  });
}

/** Calls the backend and checks the answer's shape: another shape is an error to show, not a throw while drawing. */
async function ask<T>(handler: string, args: Record<string, unknown>, check: (answer: unknown) => T | null): Promise<T> {
  const got = await askBackend(handler, args, check, `The backend's answer to ${handler} was not what the tab expects.`);
  if (!got.ok) throw new Error(got.reason);
  return got.value;
}

async function readFiles(): Promise<void> {
  files = await ask("files", {}, asFiles);
}

/** Reads the jobs, on Containers and on Connections, and tells those that failed since (`failures.ts`). */
async function readJobs(): Promise<void> {
  [ups, actions, scans] = await Promise.all([ask("upRuns", {}, asUps), ask("actions", {}, asActions), ask("scanState", {}, asScans)]);
  jobs.tellRead({ ups, actions, scans }, actionTarget);
  // An engine start or stop that failed: no use waiting for the engine any more.
  if (actions.some((a) => a.kind.startsWith("engine") && a.state === "failed")) engineUntil = 0;
}

async function readContainers(): Promise<void> {
  [containers] = await Promise.all([ask("containers", { all, ...asking() }, asContainers), readJobs()]);
}

/** A kept project or focus the engine no longer lists falls back to the default. */
async function readConnections(): Promise<void> {
  const [read] = await Promise.all([ask("connections", { ...(project ? { project } : {}), ...asking() }, asConnections), readJobs()]);
  connections = read;
  if (read.state !== "available") return;
  if (project !== null && read.project !== project) keptProject.clear();
  project = read.project;
  if (focus !== null && !read.services.some((s) => s.name === focus)) setFocus(null, false);
}

const READS: Record<Tab, () => Promise<void>> = { files: readFiles, containers: readContainers, connections: readConnections };

/** Reads `page`. A failure is a toast with Retry: once while it keeps failing the same way, again
 * when the person `asked` (Read again, Retry); what was read stays on screen. */
async function readPage(page: Tab, asked = false): Promise<void> {
  const failure = await working(() => READS[page]().then(() => null, (e: unknown) => toastText(w.t("read.failed", { what: w.t(`read.${page}`), reason: plain(message(e)) }))));
  PAGES[page].failed = failure !== null;
  PAGES[page].teller.end(failure, asked, retry());
  if (page === "containers") showAskedLogs();
  render();
}

/** Whether the tab follows closely: the engine is powering, compose runs or a scan samples. */
function following(): boolean {
  return engineUntil > Date.now() || ups.some((u) => u.state === "running") || actions.some((a) => a.state === "running") || (connections?.state === "available" && connections.scan?.state === "running");
}

/** Reads Containers and Connections every `refreshSeconds` (every two seconds while `following`), while
 * shown; Files is read only on demand. `readPage` tells a failure, so a read never rejects. */
const poll = poller<void>({
  read: () => (tab === "files" ? Promise.resolve() : readPage(tab, fresh)),
  onAnswer: () => {
    if (engineUntil > 0 && containers && (containers.state === "available") === engineOn) {
      engineUntil = 0;
      render();
    }
  },
  everyMs: () => (following() ? 2000 : settings.refreshSeconds * 1000),
  isVisible: () => visible() && tab !== "files",
  readOnStart: false,
});

/** Reads the open view again, and waits for it; the poller times the next read. `again`: the
 * person pressed Read again or Retry, so the engine is asked even if it just said it could not list. */
async function refresh(again = false): Promise<void> {
  fresh = again;
  try {
    if (tab === "files") await readPage("files", again);
    else await poll.now();
  } finally {
    fresh = false;
  }
}

// ---- the address -----------------------------------------------------------------------------

/** Says in the address what is shown: the page, and on Containers the container whose log is open. */
function address(replace = false): void {
  navigate({ path: [tab], query: tab === "containers" && logsOf ? { logs: logsOf.id } : {}, ...(replace ? { replace } : {}) });
}

/** Shows `next`, as the tabs, Up or the engine's button ask. */
function goTo(next: Tab): void {
  tab = next;
  address();
}

/** Takes the page and the log the address names (pages.ts); the log waits for the containers. */
function useAddress(context: unknown): void {
  const asked = addressOf(context);
  tab = asked.tab;
  if (tab === "containers") askedLogs = asked.logs;
}

/** Once the containers are read, opens the log the address names; one no longer listed is dropped from it. */
function showAskedLogs(): void {
  const id = askedLogs;
  if (id === undefined || containers?.state !== "available") return;
  askedLogs = undefined;
  if (id === null) {
    logsOf = null;
    return;
  }
  if (logsOf?.id === id) return;
  const found = containers.containers.find((c) => c.id === id);
  if (found) void openLogs(found, false);
  else if (tab === "containers") address(true);
}

// ---- actions ---------------------------------------------------------------------------------

function filesView(): Child[] {
  return files ? filesPage(w, files, ups, busy, askUp) : [nothingYet("files")];
}

/** A page's place while it has nothing to draw: its read under way, or not loaded (its read failed) with Retry. */
function nothingYet(page: Tab): ElementNode {
  return PAGES[page].failed ? notLoadedPage(w.t(`notLoaded.${page}`), retry()) : pending(w.t(`reading.${page}`));
}

/** Up: the first time for a file, asks first; a cloned repository's compose file runs as the person. */
function askUp(file: string): void {
  if (upConfirmed.has(file)) return void up(file);
  confirmUp = file;
  render();
}

async function up(file: string): Promise<void> {
  goTo("containers");
  await launch(upFailure(file), async () => {
    const run = asUp(await call("up", { file }));
    if (run) jobs.answered(upKey(run), run, upFailure(file));
  });
  await refresh();
}

/** Starts or stops containers: the backend answers at once with the action, run in the background, which the tab follows. */
async function act(handler: "start" | "stop", ids: string[]): Promise<void> {
  const started = await launch(actionFailure(handler, actionTarget({ ids })), async () => {
    const action = await ask(handler, { ids }, asAction);
    actions = [...actions.filter((a) => a.kind === "engineStart" || a.kind === "engineStop"), action];
    jobs.answered(actionKey(action), action, actionFailure(handler, actionTarget(action)));
  });
  if (started) await refresh();
}

const start = (ids: string[]) => act("start", ids);
const stop = (ids: string[]) => act("stop", ids);

/** Starts or stops the engine (Docker Desktop or the Podman machine) in the background, then follows
 * it every two seconds for a minute and a half, until the containers answer (or stop answering). */
async function power(on: boolean): Promise<void> {
  confirmStop = false;
  const kind = on ? "engineStart" : "engineStop";
  const started = await launch(actionFailure(kind, ""), async () => {
    const action = await ask(kind, {}, asAction);
    actions = [action, ...actions.filter((a) => a.kind === "start" || a.kind === "stop")];
    jobs.answered(actionKey(action), action, actionFailure(kind, ""));
  });
  if (!started) return;
  engineUntil = Date.now() + 90_000;
  engineOn = on;
  goTo("containers");
  await refresh();
}

/** Reads a container's log into the pane beside the list (said in the address unless it asked); a failure is a toast, and the pane says not loaded. */
async function openLogs(container: Container, say = true): Promise<void> {
  logsOf = container;
  logLines = null;
  logFailed = false;
  if (say) address();
  await working(async () => {
    try {
      logLines = await ask("logs", { id: container.id }, asLogLines);
    } catch (e) {
      logFailed = true;
      tellFailure({ id: "docker-read-log", title: w.t("log.failed", { name: plain(container.name) }) }, message(e));
    }
  });
}

/** What replaces the list, on Containers and on Connections, when the engine cannot list containers. */
function engineDownView(down: EngineDown): Child[] {
  return [engineUntil > Date.now() && engineOn ? pending(w.t("reading.engine")) : engineDown(w, down)];
}

function containersView(): Child[] {
  const out: Child[] = ups.map((u) => upRunRow(w, u));
  if (!containers) return [...out, nothingYet("containers")];
  if (containers.state !== "available") return [...out, ...engineDownView(containers)];
  if (containers.containers.length === 0) {
    return [...out, el("ui-empty", { title: w.t("containers.none"), text: w.t("containers.noneText") })];
  }
  const actions = { busy, start: (id: string) => void start([id]), stop: (id: string) => void stop([id]), logs: (c: Container) => void openLogs(c) };
  out.push(containersTable(w, containers.containers, actions));
  return out;
}

async function scan(seconds?: number): Promise<void> {
  if (!project) return;
  const target = project;
  await launch(scanFailure(target), () => call("scan", seconds === undefined ? { project: target } : { project: target, seconds }));
  await refresh();
}

async function stopScan(): Promise<void> {
  await launch({ id: "docker-scan-stop", title: w.t("scan.stopFailed") }, () => call("scanStop", project ? { project } : {}));
  await refresh();
}

/** The containers of the open project that run a compose service. */
function containersOf(service: string): Container[] {
  if (containers?.state !== "available") return [];
  return containers.containers.filter((c) => c.service === service && (!project || c.composeProject === project));
}

/** Opens the right-click menu of a graph node; the containers are read first when this tab has none yet. */
async function openNodeMenu(service: string, at: { x: number; y: number }): Promise<void> {
  if (!containers) await readPage("containers");
  nodeMenu = { service, at };
  render();
}

/** Focuses the graph on `service` (null: none), kept; `draw`: drawn at once. */
function setFocus(service: string | null, draw = true): void {
  focus = service;
  keptFocus.set(service);
  if (draw) render();
}

/** The menu of a node: the actions the Containers table offers for its container(s), and the focus. */
function nodeMenuNode(menu: { service: string; at: { x: number; y: number } }): ElementNode {
  return nodeMenuOf(w, menu, {
    containers: containersOf(menu.service),
    focused: focus === menu.service,
    busy,
    dismiss: () => { nodeMenu = null; },
    close: () => { nodeMenu = null; render(); },
    focus: () => setFocus(focus === menu.service ? null : menu.service),
    logs: (c) => { goTo("containers"); void openLogs(c); },
    start: (ids) => void start(ids),
    stop: (ids) => void stop(ids),
  });
}

const CONNECTION_ACTIONS: Record<ConnectionsAction, () => void> = {
  scan: () => void scan(), single: () => void scan(0), longer: () => void scan(120), stop: () => void stopScan(),
  mermaid: () => { mermaidOpen = true; render(); },
};

function connectionsView(): Child[] {
  if (!connections) return [nothingYet("connections")];
  if (connections.state !== "available") return engineDownView(connections);
  const s = connections.scan;
  const out: Child[] = [];
  for (const note of connections.notes) out.push(el("ui-text", { size: "small", tone: "warning" }, [plain(note)]));
  if (!connections.project) return out;
  for (const note of s?.notes ?? []) out.push(el("ui-text", { size: "small" }, [plain(note)]));
  const shared = sharedServices(connections.links, settings.sharedCallers);
  const graph: GraphOptions = { project, focus, select: (id) => setFocus(focus === id ? null : id), contextmenu: (service, at) => void openNodeMenu(service, at) };
  if (shape === "graph") return [...out, graphView(w, connections.services, connections.links, shared, graph)];
  return [...out, ...tableView(w, connections, shared)];
}

const VIEWS: Record<Tab, () => Child[]> = { files: filesView, containers: containersView, connections: connectionsView };

/** Each page's own toolbar, under the tabs; Files has none, and Containers none without a list to act on. */
const BARS: Record<Tab, () => ElementNode | null> = {
  files: () => null,
  containers: () => (containers?.state === "available"
    ? containersBar(w, { list: containers.containers, busy, all, start: (ids) => void start(ids), stop: (ids) => void stop(ids), every: (on) => { all = on; keptAll.set(on); void refresh(); } })
    : null),
  connections: () => (connections?.state === "available"
    ? connectionsBar(w, {
        projects: connections.projects, project, open: Boolean(connections.project), scan: connections.scan, busy, shape, focus, scanSeconds: settings.scanSeconds,
        setProject: (p) => { project = p; keptProject.set(p); void refresh(); },
        setShape: (s) => { shape = s; keptShape.set(s); render(); },
        clearFocus: () => setFocus(null),
        act: (key) => CONNECTION_ACTIONS[key](),
      })
    : null),
};

// ---- drawing ---------------------------------------------------------------------------------

/** The header's buttons: Read again, and the engine's. */
const HEAD: Record<string, () => void> = {
  refresh: () => void refresh(true),
  engineStart: () => void power(true),
  engineStop: () => { confirmStop = true; render(); },
};

/** Above the tab: Stop engine's and Up's confirmations, and on Connections the Mermaid dialog and a node's menu. */
function overlay(): ElementNode | null {
  const out: Child[] = [];
  if (confirmStop) out.push(confirmStopDialog(w, () => void power(false), () => { confirmStop = false; render(); }));
  if (confirmUp !== null) {
    const file = confirmUp;
    out.push(confirmUpDialog(w, file, () => { confirmUp = null; upConfirmed.add(file); void up(file); }, () => { confirmUp = null; render(); }));
  }
  if (tab === "connections" && connections?.state === "available" && connections.project) {
    const c = connections;
    if (mermaidOpen) out.push(mermaidDialog(w, mermaid(c.services.map((x) => x.name), c.links), () => { mermaidOpen = false; render(); }));
    if (nodeMenu) out.push(nodeMenuNode(nodeMenu));
  }
  return out.length > 0 ? el("ui-stack", { gap: 0 }, out) : null;
}

/** Draws what changed: each part is built again only when what it shows did (frame.ts). */
function render(): void {
  const sig = (...parts: unknown[]): string => JSON.stringify([w.locale, ...parts]);
  const waiting = engineUntil > Date.now() && engineOn;
  const failed = PAGES[tab].failed;
  // The graph and the tables hold no button that `busy` turns off: a read does not draw them again.
  const page = { files: () => [files, ups, busy], containers: () => [ups, containers, busy, waiting], connections: () => [connections, shape, focus, project, settings.sharedCallers, waiting] }[tab]();
  const now = Date.now() / 1000;
  const shown = actions.filter((a) => a.state === "running" || now - (a.endedAt ?? now) < ACTION_SHOWN_S);
  const log = tab === "containers" ? logsOf : null;
  const pageOf = tab === "containers" ? containers : tab === "connections" ? connections : null;
  frame.draw({
    key: sig(tab, log?.id ?? null),
    page: tab,
    labels: { page: log ? w.t("containers.label") : w.t("title"), pane: w.t("containers.pane"), log: w.t("log.label") },
    header: { key: sig(busy, engineItem(containers, busy)), build: () => header(w, busy, engineItem(containers, busy), (key) => HEAD[key]?.()) },
    strip: { key: sig(tab), build: () => tabStrip(w, tab, (next) => { goTo(next); void refresh(); }) },
    bar: { key: sig(tab, busy, all, shape, focus, project, settings.scanSeconds, pageOf), build: () => { const b = BARS[tab](); return b ? el("ui-stack", { padInline: 3, padBlock: 2 }, [b]) : null; } },
    rows: { key: sig(shown), build: () => (shown.length > 0 ? el("ui-stack", { gap: 2 }, [...shown.map((a) => actionRow(a, actionWhat(a.kind, actionTarget(a)))), el("ui-stack", { gap: 0 }, [])]) : null) }, // the empty last stack: the space above the body
    body: { key: sig(tab, failed, page), build: () => el("ui-stack", { gap: 2 }, VIEWS[tab]()) },
    log: log ? { id: log.id, key: sig(log, logLines, logFailed, busy), build: () => logPane(w, { of: log, lines: logLines, failed: logFailed, busy, reload: () => void openLogs(log, false), close: () => { logsOf = null; address(); render(); } }) } : null,
    overlay: { key: sig(tab, confirmStop, confirmUp, mermaidOpen ? connections : null, nodeMenu, nodeMenu ? [busy, focus, containersOf(nodeMenu.service)] : null), build: overlay },
  });
}

onInit(async (context, init) => {
  w = strings(init.locale);
  // The choices the person left, and the page the address names, before the first draw.
  await keptState().load();
  [all, shape, project, focus] = [keptAll.get(), keptShape.get(), keptProject.get(), keptFocus.get()];
  useAddress(context);
  render();
  try {
    settings = asSettings(await call<unknown>("settings", {}), settings);
  } catch {
    // The defaults stand.
  }
  await readPage("files");
  poll.start();
  await refresh();
});

// Back, Forward or a link: the page and the log the address names.
onContext((context) => {
  const before = tab;
  useAddress(context);
  if (tab !== before) void refresh();
  showAskedLogs();
  render();
});

onEnvironmentChange((environment) => {
  w = strings(environment.locale);
  render();
});

onDispose(() => { poll.stop(); });
