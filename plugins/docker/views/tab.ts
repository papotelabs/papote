// The Docker tab (wiki: Docker plugin › The tab), run by the shell in a Web Worker. Three views:
// Files (Dockerfiles and compose files, read from disk), Containers (the workspace's, or
// every one on the machine; Start and Stop, Up for a compose file with its run, logs) and
// Connections (which compose services call which, as a graph or a table; a scan adds the links
// seen in the sockets). Engine and container actions run in the backend's background and the tab
// follows them (`actions`); Up asks first, once per file. Prompts: `prompts.ts`; the Connections
// graph, table, node menu and Mermaid dialog: `connections.ts`; the words: `strings.ts`. A failure
// is a toast (`failures.ts`), never text in the layout.

import { ROOT_ID, ReadTeller, ask as askBackend, call, el, errorMessage, insert, notLoaded, notLoadedPage, onDispose, onEnvironmentChange, onInit, poller, remove, send, visible, type Child, type ElementNode, type RetryAction, type ToolbarItem } from "@papote/plugin/view";
import { strings, type Strings } from "./strings.ts";
import { asAction, asActions, asConnections, asContainers, asFiles, asLogLines, asScans, asSettings, asUp, asUps, plain } from "./answers.ts";
import { JobTeller, actionFailure, actionKey, actionWhat, scanFailure, targetOf, tellFailure, toastText, upFailure, upKey, type Failure } from "./failures.ts";
import { confirmStopDialog, confirmUpDialog } from "./prompts.ts";
import { graphView, mermaidDialog, nodeMenuOf, tableView, type GraphOptions } from "./connections.ts";
import { actionRow, composeRows, containersTable, dockerfileRow, scanBadge, upRunRow } from "./rows.ts";
import { engineDown, pending, type EngineDown } from "./states.ts";
import {
  LOG_MENU, logFacts, mermaid, sharedServices,
  type Action, type Connections, type Container, type Containers, type DockerFiles, type LogLine, type Scan, type Settings, type UpRun,
} from "./model.ts";

const TABS = ["files", "containers", "connections"] as const;
type Tab = (typeof TABS)[number];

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
let logLines: LogLine[] | null = null;
let logFailed = false;
let busy = false;
let mermaidOpen = false;
let confirmStop = false;
let rootNode: ElementNode | null = null;
let shape: "graph" | "table" = "graph";
let focus: string | null = null;
/** The graph node whose right-click menu is open, and where. */
let nodeMenu: { service: string; at: { x: number; y: number } } | null = null;
/** Until when the tab follows the engine every two seconds, and which state it waits for. */
let engineUntil = 0;
let engineOn = true;
/** Read again (or Retry) was pressed: the read under way asks the engine whatever the backend keeps of its last answer, and tells a failure again. */
let fresh = false;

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

async function readConnections(): Promise<void> {
  const [read] = await Promise.all([ask("connections", { ...(project ? { project } : {}), ...asking() }, asConnections), readJobs()]);
  connections = read;
  if (read.state === "available") project = read.project;
}

const READS: Record<Tab, () => Promise<void>> = { files: readFiles, containers: readContainers, connections: readConnections };

/** Reads `page`. A failure is a toast with Retry: once while it keeps failing the same way, again
 * when the person `asked` (Read again, Retry); what was read stays on screen. */
async function readPage(page: Tab, asked = false): Promise<void> {
  const failure = await working(() => READS[page]().then(() => null, (e: unknown) => toastText(w.t("read.failed", { what: w.t(`read.${page}`), reason: plain(message(e)) }))));
  PAGES[page].failed = failure !== null;
  PAGES[page].teller.end(failure, asked, retry());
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

/** A page's place while it has nothing to draw: its read under way, or not loaded (its read failed) with Retry. */
const nothingYet = (page: Tab): ElementNode => (PAGES[page].failed ? notLoadedPage(w.t(`notLoaded.${page}`), retry()) : pending(w.t(`reading.${page}`)));

function filesView(): Child[] {
  if (!files) return [nothingYet("files")];
  const out: Child[] = [];
  for (const problem of files.problems) out.push(el("ui-text", { size: "small", tone: "warning" }, [plain(problem)]));
  if (files.dockerfiles.length === 0 && files.composeFiles.length === 0) {
    out.push(el("ui-empty", { title: w.t("files.none"), text: w.t("files.noneText") }));
    return out;
  }
  out.push(el("ui-heading", { level: 3 }, [w.t("files.compose")]));
  for (const compose of files.composeFiles) {
    out.push(...composeRows(w, compose, ups.some((u) => u.file === compose.path && u.state === "running"), busy, () => askUp(compose.path)));
  }
  out.push(el("ui-divider", {}), el("ui-heading", { level: 3 }, [w.t("files.dockerfiles")]));
  for (const file of files.dockerfiles) out.push(dockerfileRow(w, file));
  return out;
}

/** Up: the first time for a file, asks first; a cloned repository's compose file runs as the person. */
function askUp(file: string): void {
  if (upConfirmed.has(file)) return void up(file);
  confirmUp = file;
  render();
}

async function up(file: string): Promise<void> {
  tab = "containers";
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
  tab = "containers";
  await refresh();
}

/** The engine's action in the header: Start when the containers could not be listed, Stop when they were. */
function engineItem(): ToolbarItem | null {
  if (!containers || containers.state === "missing") return null;
  if (containers.state !== "available") return { key: "engineStart", label: "Start engine", icon: "power", tone: "primary", disabled: busy };
  return { key: "engineStop", label: "Stop engine", icon: "power", danger: true, disabled: busy, show: "auto" };
}

/** Reads a container's log into the pane beside the list; a failure is a toast, and the pane says not loaded. */
async function openLogs(container: Container): Promise<void> {
  logsOf = container;
  logLines = null;
  logFailed = false;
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

/**
 * The Containers page's toolbar, under the tabs: Show every container as its control; the actions
 * that start every stopped container of the project, or stop every running one.
 */
function containersBar(): ElementNode {
  const list = containers?.state === "available" ? containers.containers : [];
  const stopped = list.filter((c) => c.inProject && c.state !== "running").map((c) => c.id);
  const running = list.filter((c) => c.inProject && c.state === "running").map((c) => c.id);
  const items: ToolbarItem[] = [];
  if (stopped.length > 0) items.push({ key: "start", label: w.plural("containers.startStopped", stopped.length), icon: "play", disabled: busy });
  if (running.length > 0) items.push({ key: "stop", label: w.plural("containers.stopRunning", running.length), icon: "square", disabled: busy, show: "auto" });
  const press: Record<string, () => void> = { start: () => void start(stopped), stop: () => void stop(running) };
  const every = el("ui-checkbox", { label: w.t("containers.every"), checked: all }, [], { change: (e) => { all = e.checked; void refresh(); } });
  return el("ui-page-toolbar", { label: w.t("containers.label"), overflowLabel: w.t("containers.more"), items }, [every], { press: ({ key }) => { press[key]?.(); } });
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

/** The log pane beside the containers: its header (the container, Read again, Close), then the lines. */
function logsView(): ElementNode | null {
  if (!logsOf) return null;
  const of = logsOf;
  // The place docker.log: the wand ("Debug with agent", a prepared conversation with the docker
  // engineer) and a right-click carry the container and the end of its log; no log yet, no facts.
  // On a box around the header, which takes no `menu` itself.
  const menu = logLines && logLines.length > 0 ? { menu: LOG_MENU, menuContext: logFacts(of, logLines) } : {};
  const items: ToolbarItem[] = [
    { key: "reload", label: w.t("log.reload"), icon: "rotate-cw", iconOnly: true, disabled: busy },
    { key: "close", label: w.t("log.close"), icon: "x", iconOnly: true },
  ];
  const head = el("ui-stack", { gap: 0, ...menu }, [
    el("ui-page-header", { title: w.t("log.title", { name: plain(of.name) }), icon: "scroll-text" }, [
      el("ui-page-toolbar", { label: w.t("log.label"), overflowLabel: w.t("log.more"), items }, [], {
        press: ({ key }) => {
          if (key === "reload") void openLogs(of);
          else if (key === "close") { logsOf = null; render(); }
        },
      }),
    ]),
  ]);
  const lines: Child[] = [];
  if (!logLines) lines.push(logFailed ? notLoaded(w.t("notLoaded.log"), { label: w.t("retry"), run: () => void openLogs(of) }) : el("ui-spinner", { label: w.t("reading.log") }));
  else if (logLines.length === 0) lines.push(el("ui-text", { size: "small" }, [w.t("log.empty")]));
  for (const line of logLines ?? []) lines.push(el("ui-text", { size: "small", tone: line.stream === "stderr" ? "warning" : "neutral" }, [plain(line.text) || " "]));
  return el("ui-stack", { gap: 0 }, [head, el("ui-stack", { gap: 0, pad: 3 }, lines)]);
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

/** The menu of a node: the actions the Containers table offers for its container(s), and the focus. */
function nodeMenuNode(menu: { service: string; at: { x: number; y: number } }): ElementNode {
  return nodeMenuOf(w, menu, {
    containers: containersOf(menu.service),
    focused: focus === menu.service,
    busy,
    dismiss: () => { nodeMenu = null; },
    close: () => { nodeMenu = null; render(); },
    focus: () => { focus = focus === menu.service ? null : menu.service; render(); },
    logs: (c) => { tab = "containers"; void openLogs(c); },
    start: (ids) => void start(ids),
    stop: (ids) => void stop(ids),
  });
}

/** The project switch, when the workspace has several compose projects. */
function projectSwitch(projects: string[]): ElementNode {
  return el("ui-segmented", { label: w.t("conn.project"), collapse: true, value: project ?? "", options: projects.map((p) => ({ value: p, label: plain(p) })) }, [], {
    change: ({ value }) => {
      const next = projects.find((p) => p === value);
      if (next === undefined) return;
      project = next;
      void refresh();
    },
  });
}

/**
 * The Connections page's toolbar, under the tabs: the project, Graph / Table, the focus and the
 * scan's badge as controls; the scan's buttons and Copy as Mermaid as actions. `open`: a project is
 * open, so there is something to scan and draw.
 */
function connectionsBar(projects: string[], open: boolean, s: Scan | null | undefined): ElementNode | null {
  const controls: ElementNode[] = projects.length > 1 ? [projectSwitch(projects)] : [];
  const items: ToolbarItem[] = [];
  if (open) {
    const running = s?.state === "running";
    const off = busy || running;
    controls.push(el("ui-segmented", { label: w.t("conn.showAs"), value: shape, options: [{ value: "graph", label: w.t("conn.graph") }, { value: "table", label: w.t("conn.table") }] }, [], {
      change: ({ value }) => { shape = value === "table" ? "table" : "graph"; render(); },
    }));
    if (focus) controls.push(el("ui-chip", { selected: true, label: w.t("conn.focus", { name: plain(focus) }) }, [], { press: () => { focus = null; render(); } }));
    if (s) controls.push(scanBadge(w, s, running));
    items.push(
      { key: "scan", label: w.t("conn.scan", { seconds: settings.scanSeconds }), tone: "primary", disabled: off },
      { key: "single", label: w.t("conn.single"), disabled: off, show: "auto" },
      { key: "longer", label: w.t("conn.longer"), disabled: off, show: "auto" },
      ...(running ? [{ key: "stop", label: w.t("conn.stop"), tone: "danger" as const }] : []),
      { key: "mermaid", label: w.t("conn.mermaid"), show: "auto" },
    );
  }
  if (controls.length === 0 && items.length === 0) return null;
  const actions: Record<string, () => void> = {
    scan: () => void scan(), single: () => void scan(0), longer: () => void scan(120), stop: () => void stopScan(),
    mermaid: () => { mermaidOpen = true; render(); },
  };
  return el("ui-page-toolbar", { label: w.t("tab.connections"), overflowLabel: w.t("conn.more"), items }, controls, { press: ({ key }) => { actions[key]?.(); } });
}

function connectionsView(): Child[] {
  if (!connections) return [nothingYet("connections")];
  if (connections.state !== "available") return engineDownView(connections);
  const s = connections.scan;
  const out: Child[] = [];
  for (const note of connections.notes) out.push(el("ui-text", { size: "small", tone: "warning" }, [plain(note)]));
  if (!connections.project) return out;
  for (const note of s?.notes ?? []) out.push(el("ui-text", { size: "small" }, [plain(note)]));
  const shared = sharedServices(connections.links, settings.sharedCallers);
  if (mermaidOpen) out.push(mermaidDialog(w, mermaid(connections.services.map((x) => x.name), connections.links), () => { mermaidOpen = false; render(); }));
  if (nodeMenu) out.push(nodeMenuNode(nodeMenu));
  const graph: GraphOptions = { project, focus, select: (id) => { focus = focus === id ? null : id; render(); }, contextmenu: (service, at) => void openNodeMenu(service, at) };
  if (shape === "graph") return [...out, graphView(w, connections.services, connections.links, shared, graph)];
  return [...out, ...tableView(w, connections, shared)];
}

const VIEWS: Record<Tab, () => Child[]> = { files: filesView, containers: containersView, connections: connectionsView };

/** Each page's own toolbar, under the tabs; Files has none, and Containers none without a list to act on. */
const BARS: Record<Tab, () => ElementNode | null> = {
  files: () => null,
  containers: () => (containers?.state === "available" ? containersBar() : null),
  connections: () => (connections?.state === "available" ? connectionsBar(connections.projects, Boolean(connections.project), connections.scan) : null),
};

/** The tab's header: Docker, Read again and the engine's button. */
function header(): ElementNode {
  const items: ToolbarItem[] = [{ key: "refresh", label: busy ? w.t("head.reading") : w.t("head.refresh"), icon: "rotate-cw", disabled: busy }];
  const engine = engineItem();
  if (engine) items.push(engine);
  const press: Record<string, () => void> = {
    refresh: () => void refresh(true),
    engineStart: () => void power(true),
    engineStop: () => { confirmStop = true; render(); },
  };
  return el("ui-page-header", { title: w.t("title"), icon: "container" }, [
    el("ui-page-toolbar", { label: w.t("head.label"), overflowLabel: w.t("head.more"), items }, [], { press: ({ key }) => { press[key]?.(); } }),
  ]);
}

function render(): void {
  const tabs = TABS.map((key) => el("ui-tab", { key, label: w.t(`tab.${key}`), current: tab === key }));
  const strip = el("ui-stack", { padInline: 3, padBlock: 1 }, [
    el("ui-tabs", { label: w.t("title"), collapse: true }, tabs, {
      select: ({ key }) => {
        const next = TABS.find((t) => t === key);
        if (next === undefined) return;
        tab = next;
        void refresh();
      },
    }),
  ]);
  const bar = BARS[tab]();
  const body = VIEWS[tab]();
  const main: Child[] = [];
  if (confirmStop) main.push(confirmStopDialog(w, () => void power(false), () => { confirmStop = false; render(); }));
  if (confirmUp !== null) {
    const file = confirmUp;
    main.push(confirmUpDialog(w, file, () => { confirmUp = null; upConfirmed.add(file); void up(file); }, () => { confirmUp = null; render(); }));
  }
  const now = Date.now() / 1000;
  const shown = actions.filter((a) => a.state === "running" || now - (a.endedAt ?? now) < ACTION_SHOWN_S);
  main.push(...shown.map((a) => actionRow(a, actionWhat(a.kind, actionTarget(a)))), ...body);
  const log = tab === "containers" ? logsView() : null;
  const content: Child = log
    ? el("ui-splitter", { label: w.t("containers.pane"), value: 55, min: 30, max: 75 }, [
        el("ui-scroll", { label: w.t("containers.label") }, [el("ui-stack", { gap: 2, pad: 3 }, main)]),
        el("ui-scroll", { label: w.t("log.label") }, [log]),
      ])
    : el("ui-scroll", { label: w.t("title") }, [el("ui-stack", { gap: 2, pad: 3 }, main)]);
  const next = el("ui-stack", { gap: 0 }, [header(), strip, ...(bar ? [el("ui-stack", { padInline: 3, padBlock: 2 }, [bar])] : []), content]);
  send(...(rootNode ? [remove(ROOT_ID, 0)] : []), insert(ROOT_ID, 0, next));
  rootNode = next;
}

onInit(async (_context, init) => {
  w = strings(init.locale);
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

onEnvironmentChange((environment) => {
  w = strings(environment.locale);
  render();
});

onDispose(() => { poll.stop(); });
