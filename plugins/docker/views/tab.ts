// The Docker tab (wiki: Docker plugin › The tab), run by the shell in a Web Worker. Three views:
// Files (Dockerfiles and compose files, read from disk), Containers (the workspace's, or
// every one on the machine; Start and Stop, Up for a compose file with its run, logs) and
// Connections (which compose services call which, as a graph or a table; a scan adds the links
// seen in the sockets). Engine and container actions run in the backend's background and the tab
// follows them (`actions`); Up asks first, once per file. Prompts are in `prompts.ts`.

import { ROOT_ID, ask as askBackend, call, el, errorMessage, insert, onDispose, onInit, poller, remove, send, visible, type Child, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import { asAction, asActions, asConnections, asContainers, asFiles, asLogLines, asSettings, asUps, plain } from "./answers.ts";
import { confirmStopDialog, confirmUpDialog, missingLinks } from "./prompts.ts";
import { actionRow, containersTable, linksTable, scanBadge, servicesTable, upRunRow } from "./rows.ts";
import {
  LOG_MENU, graphOf, logFacts, mermaid, sharedServices,
  type Action, type Connections, type Container, type Containers, type DockerFiles, type Link, type LogLine, type Scan, type Service, type Settings, type Svc, type UpRun,
} from "./model.ts";

const TABS = ["files", "containers", "connections"] as const;
type Tab = (typeof TABS)[number];

let tab: Tab = "containers";
let files: DockerFiles | null = null;
let containers: Containers | null = null;
let ups: UpRun[] = [];
/** The engine's and the containers' last action, run in the background. */
let actions: Action[] = [];
/** The compose file whose Up waits for the person's yes, and those already confirmed (this tab's life). */
let confirmUp: string | null = null;
const upConfirmed = new Set<string>();
/** How long an ended action stays on screen. */
const ACTION_SHOWN_S = 60;
let connections: Connections | null = null;
let project: string | null = null;
let settings: Settings = { refreshSeconds: 10, scanSeconds: 20, sharedCallers: 6, logLines: 200 };
let all = false;
let logsOf: Container | null = null;
let logLines: LogLine[] | null = null;
/** The last action that failed: a short title, and Docker's words behind Details. */
let error: { title: string; detail: string } | null = null;
let errorOpen = false;
let busy = false;
let rootNode: ElementNode | null = null;
let shape: "graph" | "table" = "graph";
let focus: string | null = null;
let mermaidOpen = false;
/** The graph node whose right-click menu is open, and where. */
let nodeMenu: { service: string; at: { x: number; y: number } } | null = null;
let confirmStop = false;
/** Until when the tab follows the engine every two seconds, and which state it waits for. */
let engineUntil = 0;
let engineOn = true;

const message = errorMessage;

/** Runs `work`; when it fails, `title` says what failed (the bell gets it too, from the backend). */
async function guard(work: () => Promise<void>, title = "Docker did not answer"): Promise<void> {
  busy = true;
  render();
  try {
    await work();
    error = null;
  } catch (e) {
    error = { title, detail: message(e) };
    errorOpen = false;
  } finally {
    busy = false;
  }
  render();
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

async function readContainers(): Promise<void> {
  [containers, ups, actions] = await Promise.all([ask("containers", { all }, asContainers), ask("upRuns", {}, asUps), ask("actions", {}, asActions)]);
  // An engine start or stop that failed: no use waiting for the engine any more.
  if (actions.some((a) => a.kind.startsWith("engine") && a.state === "failed")) engineUntil = 0;
}

async function readConnections(): Promise<void> {
  const read = await ask("connections", project ? { project } : {}, asConnections);
  connections = read;
  if (read.state === "available") project = read.project;
}

/** Whether the tab follows closely: the engine is powering, compose runs or a scan samples. */
function following(): boolean {
  return engineUntil > Date.now() || ups.some((u) => u.state === "running") || actions.some((a) => a.state === "running") || (connections?.state === "available" && connections.scan?.state === "running");
}

/** Reads Containers and Connections every `refreshSeconds` (every two seconds while `following`), while
 * shown; Files is read only on demand. `guard` keeps a failure, so a read never rejects. */
const poll = poller<void>({
  read: () => guard(async () => {
    if (tab === "containers") await readContainers();
    else if (tab === "connections") await readConnections();
  }),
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

/** Reads the open view again, and waits for it; the poller times the next read. */
async function refresh(): Promise<void> {
  if (tab === "files") await guard(readFiles);
  else await poll.now();
}

/** What a compose service is made of: its image, or the build it comes from. */
function serviceWhat(s: Service): string {
  if (s.image) return plain(s.image);
  if (!s.build) return "";
  const dockerfile = s.dockerfile ? ` (${plain(s.dockerfile)})` : "";
  return `built from ${plain(s.build)}${dockerfile}`;
}

function composeRows(compose: DockerFiles["composeFiles"][number]): Child[] {
  const run = ups.find((u) => u.file === compose.path);
  const running = run?.state === "running";
  const out: Child[] = [el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-link", { href: `file:${compose.path}` }, [plain(compose.path)]),
    el("ui-button", { size: "small", disabled: busy || running }, [running ? "Bringing up…" : "Up"], { press: () => askUp(compose.path) }),
  ])];
  for (const s of compose.services) {
    out.push(el("ui-row", { gap: 2, align: "center" }, [el("ui-text", {}, [plain(s.name)]), el("ui-text", { size: "small" }, [serviceWhat(s)])]));
  }
  return out;
}

function dockerfileRow(file: DockerFiles["dockerfiles"][number]): ElementNode {
  const stages = file.stages.map((s) => plain(s.name ? `${s.name}: ${s.image}` : s.image)).join(" → ");
  const ports = file.exposes.length > 0 ? ` · exposes ${file.exposes.map((x) => plain(x)).join(", ")}` : "";
  return el("ui-stack", { gap: 1 }, [el("ui-link", { href: `file:${file.path}` }, [plain(file.path)]), el("ui-text", { size: "small" }, [`${stages}${ports}`])]);
}

function filesView(): Child[] {
  if (!files) return [el("ui-spinner", { label: "Reading the Docker files" })];
  const out: Child[] = [];
  for (const problem of files.problems) out.push(el("ui-text", { size: "small", tone: "warning" }, [plain(problem)]));
  if (files.dockerfiles.length === 0 && files.composeFiles.length === 0) {
    out.push(el("ui-empty", { title: "No Docker files", text: "No Dockerfile or compose file in this workspace (hidden folders, node_modules and target are not searched)." }));
    return out;
  }
  out.push(el("ui-heading", { level: 3 }, ["Compose files"]));
  for (const compose of files.composeFiles) out.push(...composeRows(compose));
  out.push(el("ui-divider", {}), el("ui-heading", { level: 3 }, ["Dockerfiles"]));
  for (const file of files.dockerfiles) out.push(dockerfileRow(file));
  return out;
}

/** Up: the first time for a file, asks first; a cloned repository's compose file runs as the person. */
function askUp(file: string): void {
  if (upConfirmed.has(file)) {
    void up(file);
    return;
  }
  confirmUp = file;
  render();
}

async function up(file: string): Promise<void> {
  tab = "containers";
  await guard(async () => {
    await call("up", { file });
  }, `Bringing up ${plain(file)} failed`);
  await refresh();
}

/** Starts or stops containers: the backend answers at once with the action, run in the background, which the tab follows. */
async function act(handler: "start" | "stop", ids: string[], title: string): Promise<void> {
  await guard(async () => {
    const action = await ask(handler, { ids }, asAction);
    actions = [...actions.filter((a) => a.kind === "engineStart" || a.kind === "engineStop"), action];
  }, title);
  if (!error) await refresh();
}

const start = (ids: string[]) => act("start", ids, ids.length === 1 ? "Starting the container failed" : "Starting the containers failed");
const stop = (ids: string[]) => act("stop", ids, ids.length === 1 ? "Stopping the container failed" : "Stopping the containers failed");

/** Starts or stops the engine (Docker Desktop or the Podman machine) in the background, then follows
 * it every two seconds for a minute and a half, until the containers answer (or stop answering). */
async function power(on: boolean): Promise<void> {
  confirmStop = false;
  await guard(async () => {
    const action = await ask(on ? "engineStart" : "engineStop", {}, asAction);
    actions = [action, ...actions.filter((a) => a.kind === "start" || a.kind === "stop")];
  }, on ? "Starting the engine failed" : "Stopping the engine failed");
  if (error) return;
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

/** A failed action: what failed in one line, Docker's words behind Details, and a close button. */
function errorView(e: { title: string; detail: string }): ElementNode {
  return el("ui-stack", { pad: 2 }, [
    el("ui-callout", { tone: "danger", dismissible: true, dismissLabel: "Close this error", details: plain(e.detail), detailsOpen: errorOpen }, [e.title], {
      toggle: (p) => { errorOpen = p.open; render(); },
      dismiss: () => { error = null; render(); },
    }),
  ]);
}

async function openLogs(container: Container): Promise<void> {
  logsOf = container;
  logLines = null;
  await guard(async () => {
    logLines = await ask("logs", { id: container.id }, asLogLines);
  }, `Reading the log of ${plain(container.name)} failed`);
}

/** What replaces the list when the engine cannot list containers. */
function engineDownView(c: Exclude<Containers, { state: "available" }>): Child[] {
  if (engineUntil > Date.now() && engineOn) return [el("ui-spinner", { label: "The engine is starting" })];
  if (c.state === "missing") return [el("ui-empty", { title: "Docker cannot be run", text: plain(c.message), icon: "container" }, missingLinks(c.message))];
  return [el("ui-empty", { title: "Docker is not running", text: plain(c.message), icon: "container" }, [
    el("ui-text", { size: "small" }, ["The Files view still works without the engine."]),
  ])];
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
  if (stopped.length > 0) items.push({ key: "start", label: `Start the ${stopped.length} stopped`, icon: "play", disabled: busy });
  if (running.length > 0) items.push({ key: "stop", label: `Stop the ${running.length} running`, icon: "square", disabled: busy, show: "auto" });
  const press: Record<string, () => void> = { start: () => void start(stopped), stop: () => void stop(running) };
  const every = el("ui-checkbox", { label: "Show every container on this machine", checked: all }, [], { change: (e) => { all = e.checked; void refresh(); } });
  return el("ui-page-toolbar", { label: "Containers", overflowLabel: "More container actions", items }, [every], { press: ({ key }) => { press[key]?.(); } });
}

function containersView(): Child[] {
  const out: Child[] = ups.map(upRunRow);
  if (!containers) return [...out, el("ui-spinner", { label: "Asking Docker" })];
  if (containers.state !== "available") return [...out, ...engineDownView(containers)];
  if (containers.containers.length === 0) {
    return [...out, el("ui-empty", { title: "No container", text: "None of this workspace's compose files has containers yet: open Files and bring one up." })];
  }
  const actions = { busy, start: (id: string) => void start([id]), stop: (id: string) => void stop([id]), logs: (c: Container) => void openLogs(c) };
  out.push(containersTable(containers.containers, actions));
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
    { key: "reload", label: "Read again", icon: "rotate-cw", iconOnly: true, disabled: busy },
    { key: "close", label: "Close", icon: "x", iconOnly: true },
  ];
  const head = el("ui-stack", { gap: 0, ...menu }, [
    el("ui-page-header", { title: `Log of ${plain(of.name)}`, icon: "scroll-text" }, [
      el("ui-page-toolbar", { label: "Log", overflowLabel: "More log actions", items }, [], {
        press: ({ key }) => {
          if (key === "reload") void openLogs(of);
          else if (key === "close") { logsOf = null; render(); }
        },
      }),
    ]),
  ]);
  const lines: Child[] = [];
  if (!logLines) lines.push(el("ui-spinner", { label: "Reading the log" }));
  else if (logLines.length === 0) lines.push(el("ui-text", { size: "small" }, ["It has written nothing."]));
  for (const line of logLines ?? []) lines.push(el("ui-text", { size: "small", tone: line.stream === "stderr" ? "warning" : "neutral" }, [plain(line.text) || " "]));
  return el("ui-stack", { gap: 0 }, [head, el("ui-stack", { gap: 0, pad: 3 }, lines)]);
}

async function scan(seconds?: number): Promise<void> {
  if (!project) return;
  const target = project;
  await guard(async () => {
    await call("scan", seconds === undefined ? { project: target } : { project: target, seconds });
  });
  await refresh();
}

async function stopScan(): Promise<void> {
  await guard(async () => {
    await call("scanStop", project ? { project } : {});
  });
  await refresh();
}

/** The services as the `ui-graph` widget (the logic is graphOf, in model.ts); pressing a node focuses it. */
function graphView(services: Svc[], links: Link[], shared: Set<string>): ElementNode {
  const { nodes, edges } = graphOf(services, links, shared, focus);
  return el("ui-graph", {
    label: `Services of ${plain(project ?? "the project")} and who calls whom`,
    nodes,
    edges,
    groups: shared.size > 0 ? [{ id: "shared", label: "Shared" }] : [],
    selected: focus,
    focus: "neighbours",
    edgeLabels: "selected",
    legend: [
      { label: "Seen by a scan", kind: "edge" },
      { label: "Configured", kind: "edge", dashed: true },
    ],
    empty: "No service.",
  }, [], {
    select: (e) => { focus = focus === e.id ? null : e.id; render(); },
    contextmenu: (e) => { if (e.key !== undefined) void openNodeMenu(e.key, { x: e.x, y: e.y }); },
  });
}

/** The containers of the open project that run a compose service. */
function containersOf(service: string): Container[] {
  if (containers?.state !== "available") return [];
  return containers.containers.filter((c) => c.service === service && (!project || c.composeProject === project));
}

/** Opens the right-click menu of a graph node; the containers are read first when this tab has none yet. */
async function openNodeMenu(service: string, at: { x: number; y: number }): Promise<void> {
  if (!containers) await guard(readContainers);
  nodeMenu = { service, at };
  render();
}

/** The menu of a node: the actions the Containers table offers for its container(s), and the focus. */
function nodeMenuNode(menu: { service: string; at: { x: number; y: number } }): ElementNode {
  const close = () => { nodeMenu = null; render(); };
  const mine = containersOf(menu.service);
  const first = mine[0];
  const running = mine.filter((c) => c.state === "running").map((c) => c.id);
  const stopped = mine.filter((c) => c.state !== "running").map((c) => c.id);
  const pick = (act: () => void) => () => { nodeMenu = null; act(); };
  const items: ElementNode[] = [
    el("ui-menu-item", { label: focus === menu.service ? "Clear the focus" : "Focus on it" }, [], { select: pick(() => { focus = focus === menu.service ? null : menu.service; render(); }) }),
  ];
  if (first) {
    items.push(el("ui-menu-item", { label: "Logs", icon: "scroll-text", disabled: busy }, [], { select: pick(() => { tab = "containers"; void openLogs(first); }) }));
  }
  if (stopped.length > 0) items.push(el("ui-menu-item", { label: "Start", icon: "play", disabled: busy }, [], { select: pick(() => void start(stopped)) }));
  if (running.length > 0) items.push(el("ui-menu-item", { label: "Stop", icon: "square", disabled: busy }, [], { select: pick(() => void stop(running)) }));
  if (!first) items.push(el("ui-menu-item", { label: "No container for it", disabled: true }, [], { select: close }));
  return el("ui-menu", { open: true, at: menu.at, label: `Actions of ${plain(menu.service)}` }, items, { close });
}

function mermaidDialog(text: string): ElementNode {
  return el("ui-dialog", { open: true, title: "Connections as Mermaid" }, [
    el("ui-text", { size: "small" }, ["Copy it with the button: a dashed arrow is configured, a solid one was seen by a scan."]),
    el("ui-code-block", { label: "Mermaid", text, language: "mermaid", copyLabel: "Copy Mermaid", copiedLabel: "Copied" }),
    el("ui-button", { emphasis: "low" }, ["Close"], { press: () => { mermaidOpen = false; render(); } }),
  ], { close: () => { mermaidOpen = false; render(); } });
}

/** The project switch, when the workspace has several compose projects. */
function projectSwitch(projects: string[]): ElementNode {
  return el("ui-segmented", { label: "Project", collapse: true, value: project ?? "", options: projects.map((p) => ({ value: p, label: plain(p) })) }, [], {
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
    controls.push(el("ui-segmented", { label: "Show as", value: shape, options: [{ value: "graph", label: "Graph" }, { value: "table", label: "Table" }] }, [], {
      change: ({ value }) => { shape = value === "table" ? "table" : "graph"; render(); },
    }));
    if (focus) controls.push(el("ui-chip", { selected: true, label: `Focus: ${plain(focus)} ✕` }, [], { press: () => { focus = null; render(); } }));
    if (s) controls.push(scanBadge(s, running));
    items.push(
      { key: "scan", label: `Scan ${settings.scanSeconds} s`, tone: "primary", disabled: off },
      { key: "single", label: "Single pass", disabled: off, show: "auto" },
      { key: "longer", label: "Longer (2 min)", disabled: off, show: "auto" },
      ...(running ? [{ key: "stop", label: "Stop", tone: "danger" as const }] : []),
      { key: "mermaid", label: "Copy as Mermaid…", show: "auto" },
    );
  }
  if (controls.length === 0 && items.length === 0) return null;
  const actions: Record<string, () => void> = {
    scan: () => void scan(), single: () => void scan(0), longer: () => void scan(120), stop: () => void stopScan(),
    mermaid: () => { mermaidOpen = true; render(); },
  };
  return el("ui-page-toolbar", { label: "Connections", overflowLabel: "More connection actions", items }, controls, { press: ({ key }) => { actions[key]?.(); } });
}

/** The table shape: the services, then who calls whom. */
function tableView(c: Extract<Connections, { state: "available" }>, shared: Set<string>): Child[] {
  const callers = new Map<string, Set<string>>();
  for (const l of c.links) callers.set(l.to, (callers.get(l.to) ?? new Set()).add(l.from));
  const out: Child[] = [el("ui-heading", { level: 3 }, ["Services"])];
  out.push(
    servicesTable(c.services, (name) => (shared.has(name) ? (callers.get(name)?.size ?? 0) : null)),
    el("ui-heading", { level: 3 }, ["Who calls whom"]),
  );
  if (c.links.length === 0) out.push(el("ui-empty", { title: "No link known", text: "Nothing in the compose configuration names another service. Run a scan while the app is in use to see the links it makes." }));
  else out.push(linksTable(c.links));
  out.push(el("ui-text", { size: "small" }, ["Only service names, ports and variable names are kept, never a value. A link nobody used during a scan is not seen."]));
  return out;
}

function connectionsView(): Child[] {
  if (!connections) return [el("ui-spinner", { label: "Reading the compose configuration" })];
  if (connections.state !== "available") return [el("ui-text", { tone: "danger" }, [plain(connections.message)]), ...(connections.state === "missing" ? missingLinks(connections.message) : [])];
  const s = connections.scan;
  const out: Child[] = [];
  for (const note of connections.notes) out.push(el("ui-text", { size: "small", tone: "warning" }, [plain(note)]));
  if (!connections.project) return out;
  if (s?.message) out.push(el("ui-text", { size: "small", tone: "danger" }, [plain(s.message)]));
  for (const note of s?.notes ?? []) out.push(el("ui-text", { size: "small" }, [plain(note)]));
  const shared = sharedServices(connections.links, settings.sharedCallers);
  if (mermaidOpen) out.push(mermaidDialog(mermaid(connections.services.map((x) => x.name), connections.links)));
  if (nodeMenu) out.push(nodeMenuNode(nodeMenu));
  if (shape === "graph") return [...out, graphView(connections.services, connections.links, shared)];
  return [...out, ...tableView(connections, shared)];
}

const VIEWS: Record<Tab, () => Child[]> = { files: filesView, containers: containersView, connections: connectionsView };

/** Each page's own toolbar, under the tabs; Files has none. */
const BARS: Record<Tab, () => ElementNode | null> = {
  files: () => null,
  containers: containersBar,
  connections: () => (connections?.state === "available" ? connectionsBar(connections.projects, Boolean(connections.project), connections.scan) : null),
};

/** The tab's header: Docker, Read again and the engine's button. */
function header(): ElementNode {
  const items: ToolbarItem[] = [{ key: "refresh", label: busy ? "Reading…" : "Read again", icon: "rotate-cw", disabled: busy }];
  const engine = engineItem();
  if (engine) items.push(engine);
  const press: Record<string, () => void> = {
    refresh: () => void refresh(),
    engineStart: () => void power(true),
    engineStop: () => { confirmStop = true; render(); },
  };
  return el("ui-page-header", { title: "Docker", icon: "container" }, [
    el("ui-page-toolbar", { label: "Docker actions", overflowLabel: "More Docker actions", items }, [], { press: ({ key }) => { press[key]?.(); } }),
  ]);
}

function render(): void {
  const tabs = TABS.map((key) =>
    el("ui-tab", { key, label: key[0]!.toUpperCase() + key.slice(1), current: tab === key }),
  );
  const strip = el("ui-stack", { padInline: 3, padBlock: 1 }, [
    el("ui-tabs", { label: "Docker", collapse: true }, tabs, {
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
  if (confirmStop) main.push(confirmStopDialog(() => void power(false), () => { confirmStop = false; render(); }));
  if (confirmUp !== null) {
    const file = confirmUp;
    main.push(confirmUpDialog(file, () => { confirmUp = null; upConfirmed.add(file); void up(file); }, () => { confirmUp = null; render(); }));
  }
  if (error) main.push(errorView(error));
  const now = Date.now() / 1000;
  main.push(...actions.filter((a) => a.state === "running" || now - (a.endedAt ?? now) < ACTION_SHOWN_S).map(actionRow));
  main.push(...body);
  const log = tab === "containers" ? logsView() : null;
  const content: Child = log
    ? el("ui-splitter", { label: "Containers and log", value: 55, min: 30, max: 75 }, [
        el("ui-scroll", { label: "Containers" }, [el("ui-stack", { gap: 2, pad: 3 }, main)]),
        el("ui-scroll", { label: "Log" }, [log]),
      ])
    : el("ui-scroll", { label: "Docker" }, [el("ui-stack", { gap: 2, pad: 3 }, main)]);
  const next = el("ui-stack", { gap: 0 }, [header(), strip, ...(bar ? [el("ui-stack", { padInline: 3, padBlock: 2 }, [bar])] : []), content]);
  if (rootNode) send(remove(ROOT_ID, 0), insert(ROOT_ID, 0, next));
  else send(insert(ROOT_ID, 0, next));
  rootNode = next;
}

onInit(async () => {
  render();
  try {
    settings = asSettings(await call<unknown>("settings", {}), settings);
  } catch {
    // The defaults stand.
  }
  // One after the other: a read that works must not wipe the error of the one before it.
  await guard(readFiles);
  poll.start();
  await refresh();
});

onDispose(() => { poll.stop(); });
