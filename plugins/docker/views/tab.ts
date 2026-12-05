// The Docker tab (wiki: Docker plugin › The tab), run by the shell in a Web Worker. Three views:
// Files (Dockerfiles and compose files, read from disk), Containers (the workspace's, or
// every one on the machine; Start, Up for a compose file with its run, logs) and Connections (which
// compose services call which, as a table; a scan adds the links seen in the sockets).

import { ROOT_ID, call, el, insert, onInit, onVisibilityChange, remove, send, type Child, type ElementNode } from "@papote/plugin/view";
import { asConnections, asContainers, asFiles, asLogLines, asMessage, asUps, plain } from "./answers.ts";
import { containerRow, linkRow, scanBadge, serviceRow, upRunRow } from "./rows.ts";
import {
  LOG_MENU, graphOf, logFacts, mermaid, sharedServices,
  type Connections, type Container, type Containers, type DockerFiles, type Link, type LogLine, type Scan, type Service, type Settings, type Svc, type UpRun,
} from "./model.ts";

type Tab = "files" | "containers" | "connections";

/** Settings › Docker, at the Docker command setting (the shell rings the row a fragment names). */
const SETTINGS = "papote:settings/plugins/docker#setting-command";
/** Docker's store page, at Detect again, which grants a program installed since the plugin was added. */
const DETECT = "papote:settings/marketplace/docker#detect-programs";

/**
 * What a "missing" answer offers, the one step that cures it: a Docker command setting naming
 * another program is changed in Settings; a program not granted or not found is granted by
 * Detect again on Docker's Marketplace page, once it is installed.
 */
function missingLinks(message: string): Child[] {
  if (message.includes("Docker command setting")) {
    return [el("ui-link", { href: SETTINGS }, ["Open the Docker command setting and choose docker or podman"])];
  }
  return [
    el("ui-text", { size: "small" }, ["Once Docker (or Podman) is installed, open Docker's Marketplace page and press Detect again: Papote finds the program and lets this plugin run it."]),
    el("ui-link", { href: DETECT }, ["Open Detect again"]),
  ];
}

let tab: Tab = "containers";
let files: DockerFiles | null = null;
let containers: Containers | null = null;
let ups: UpRun[] = [];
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
let shown = true;
let timer: ReturnType<typeof setTimeout> | null = null;
let rootNode: ElementNode | null = null;
let shape: "graph" | "table" = "graph";
let focus: string | null = null;
let mermaidOpen = false;
let confirmStop = false;
/** What the last engine start or stop answered, until the engine is in the state it asked for. */
let engineNote: string | null = null;
/** Until when the tab follows the engine every two seconds, and which state it waits for. */
let engineUntil = 0;
let engineOn = true;

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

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
  const checked = check(await call<unknown>(handler, args));
  if (checked === null) throw new Error(`The backend's answer to ${handler} was not what the tab expects.`);
  return checked;
}

async function readFiles(): Promise<void> {
  files = await ask("files", {}, asFiles);
}

async function readContainers(): Promise<void> {
  [containers, ups] = await Promise.all([ask("containers", { all }, asContainers), ask("upRuns", {}, asUps)]);
}

async function readConnections(): Promise<void> {
  const read = await ask("connections", project ? { project } : {}, asConnections);
  connections = read;
  if (read.state === "available") project = read.project;
}

/** Reads the open view again, and schedules the next read: every `refreshSeconds`, or every two
 * seconds while compose runs or a scan samples. */
async function refresh(): Promise<void> {
  if (timer !== null) clearTimeout(timer);
  timer = null;
  await guard(async () => {
    if (tab === "files") await readFiles();
    else if (tab === "containers") await readContainers();
    else await readConnections();
  });
  if (engineUntil > 0 && containers && (containers.state === "available") === engineOn) {
    engineUntil = 0;
    engineNote = null;
    render();
  }
  if (!shown || tab === "files") return;
  const powering = engineUntil > Date.now();
  const following = powering || ups.some((u) => u.state === "running") || (connections?.state === "available" && connections.scan?.state === "running");
  timer = setTimeout(() => void refresh(), following ? 2000 : settings.refreshSeconds * 1000);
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
    el("ui-button", { size: "small", disabled: busy || running }, [running ? "Bringing up…" : "Up"], { press: () => void up(compose.path) }),
  ])];
  for (const s of compose.services) {
    out.push(el("ui-row", { gap: 2, align: "center" }, [el("ui-text", {}, [plain(s.name)]), el("ui-text", { size: "small" }, [serviceWhat(s)])]));
  }
  return out;
}

function dockerfileRow(file: DockerFiles["dockerfiles"][number]): ElementNode {
  const stages = file.stages.map((s) => plain(s.name ? `${s.name}: ${s.image}` : s.image)).join(" → ");
  const ports = file.exposes.length > 0 ? ` · exposes ${file.exposes.map(plain).join(", ")}` : "";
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

async function up(file: string): Promise<void> {
  tab = "containers";
  await guard(async () => {
    await call("up", { file });
  }, `Bringing up ${plain(file)} failed`);
  await refresh();
}

async function start(ids: string[]): Promise<void> {
  await guard(async () => {
    containers = await ask("start", { ids }, asContainers);
  }, ids.length === 1 ? "Starting the container failed" : "Starting the containers failed");
}

async function stop(ids: string[]): Promise<void> {
  await guard(async () => {
    containers = await ask("stop", { ids }, asContainers);
  }, ids.length === 1 ? "Stopping the container failed" : "Stopping the containers failed");
}

/** Starts or stops the engine (Docker Desktop or the Podman machine), then follows it every two
 * seconds for a minute and a half, until the containers answer (or stop answering). */
async function power(on: boolean): Promise<void> {
  confirmStop = false;
  await guard(async () => {
    engineNote = asMessage(await call<unknown>(on ? "engineStart" : "engineStop", {}));
  }, on ? "Starting the engine failed" : "Stopping the engine failed");
  if (error) return;
  engineUntil = Date.now() + 90_000;
  engineOn = on;
  tab = "containers";
  await refresh();
}

/** The engine's button for the header: Start when the containers could not be listed, Stop when they were. */
function engineButton(): Child[] {
  if (!containers || containers.state === "missing") return [];
  const running = containers.state === "available";
  if (!running) return [el("ui-button", { size: "small", tone: "primary", disabled: busy }, ["Start engine"], { press: () => void power(true) })];
  return [el("ui-button", { size: "small", tone: "danger", emphasis: "low", disabled: busy }, ["Stop engine"], { press: () => { confirmStop = true; render(); } })];
}

/** A failed action: what failed in one line, Docker's words behind Details, and a close button. */
function errorView(e: { title: string; detail: string }): ElementNode {
  return el("ui-stack", { gap: 1, pad: 2 }, [
    el("ui-row", { gap: 2, align: "center", wrap: true }, [
      el("ui-badge", { tone: "danger", icon: "circle-alert" }, ["Error"]),
      el("ui-text", { emphasis: "high" }, [e.title]),
      el("ui-button", { size: "small", emphasis: "low" }, [errorOpen ? "Hide details" : "Details"], { press: () => { errorOpen = !errorOpen; render(); } }),
      el("ui-icon-button", { icon: "x", label: "Close this error", size: "small" }, [], { press: () => { error = null; render(); } }),
    ]),
    ...(errorOpen ? [el("ui-code", {}, [plain(e.detail)])] : []),
  ]);
}

function confirmStopDialog(): ElementNode {
  const close = () => { confirmStop = false; render(); };
  return el("ui-dialog", { open: true, title: "Stop the engine?" }, [
    el("ui-text", {}, ["Every container on this machine stops with it, not only this workspace's."]),
    el("ui-row", { gap: 2 }, [
      el("ui-button", { tone: "danger" }, ["Stop engine"], { press: () => void power(false) }),
      el("ui-button", { emphasis: "low" }, ["Cancel"], { press: close }),
    ]),
  ], { close });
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

/** The buttons that start every stopped container of the project, or stop every running one. */
function bulkButtons(list: Container[]): Child[] {
  const stopped = list.filter((c) => c.inProject && c.state !== "running").map((c) => c.id);
  const running = list.filter((c) => c.inProject && c.state === "running").map((c) => c.id);
  const buttons: Child[] = [];
  if (stopped.length > 0) buttons.push(el("ui-button", { size: "small", disabled: busy }, [`Start the ${stopped.length} stopped`], { press: () => void start(stopped) }));
  if (running.length > 0) buttons.push(el("ui-button", { size: "small", emphasis: "low", disabled: busy }, [`Stop the ${running.length} running`], { press: () => void stop(running) }));
  return buttons.length > 0 ? [el("ui-row", { gap: 2, align: "center", wrap: true }, buttons)] : [];
}

function containersView(): Child[] {
  const out: Child[] = ups.map(upRunRow);
  out.push(el("ui-checkbox", { label: "Show every container on this machine", checked: all }, [], { change: (e) => { all = e.checked; void refresh(); } }));
  if (!containers) return [...out, el("ui-spinner", { label: "Asking Docker" })];
  if (containers.state !== "available") return [...out, ...engineDownView(containers)];
  if (containers.containers.length === 0) {
    return [...out, el("ui-empty", { title: "No container", text: "None of this workspace's compose files has containers yet: open Files and bring one up." })];
  }
  out.push(...bulkButtons(containers.containers));
  const actions = { busy, start: (id: string) => void start([id]), stop: (id: string) => void stop([id]), logs: (c: Container) => void openLogs(c) };
  containers.containers.forEach((c, index) => {
    if (index > 0) out.push(el("ui-divider", {}));
    out.push(containerRow(c, actions));
  });
  return out;
}

function logsView(): Child[] {
  if (!logsOf) return [];
  // The place docker.log: the wand ("Debug with agent", a prepared conversation with the docker
  // engineer) and a right-click carry the container and the end of its log; no log yet, no facts.
  const menu = logLines && logLines.length > 0 ? { menu: LOG_MENU, menuContext: logFacts(logsOf, logLines) } : {};
  const out: Child[] = [el("ui-row", { gap: 2, align: "center", wrap: true, ...menu }, [
    el("ui-heading", { level: 3 }, [`Log of ${plain(logsOf.name)}`]),
    el("ui-button", { size: "small", emphasis: "low", disabled: busy }, ["Read again"], { press: () => logsOf && void openLogs(logsOf) }),
    el("ui-button", { size: "small", emphasis: "low" }, ["Close"], { press: () => { logsOf = null; render(); } }),
  ])];
  if (!logLines) return [...out, el("ui-spinner", { label: "Reading the log" })];
  if (logLines.length === 0) out.push(el("ui-text", { size: "small" }, ["It has written nothing."]));
  for (const line of logLines) out.push(el("ui-text", { size: "small", tone: line.stream === "stderr" ? "warning" : "neutral" }, [plain(line.text) || " "]));
  return out;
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
    empty: "No service.",
  }, [], { select: (e) => { focus = focus === e.id ? null : e.id; render(); } });
}

function mermaidDialog(text: string): ElementNode {
  return el("ui-dialog", { open: true, title: "Connections as Mermaid" }, [
    el("ui-text", { size: "small" }, ["Select it all and copy it: a dashed arrow is configured, a solid one was seen by a scan."]),
    el("ui-text-area", { label: "Mermaid", value: text, rows: 12 }, []),
    el("ui-button", { emphasis: "low" }, ["Close"], { press: () => { mermaidOpen = false; render(); } }),
  ], { close: () => { mermaidOpen = false; render(); } });
}

/** The scan's buttons and badge. */
function scanBar(s: Scan | null | undefined): ElementNode {
  const running = s?.state === "running";
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-button", { size: "small", tone: "primary", disabled: busy || running }, [`Scan ${settings.scanSeconds} s`], { press: () => void scan() }),
    el("ui-button", { size: "small", emphasis: "low", disabled: busy || running }, ["Single pass"], { press: () => void scan(0) }),
    el("ui-button", { size: "small", emphasis: "low", disabled: busy || running }, ["Longer (2 min)"], { press: () => void scan(120) }),
    ...(running ? [el("ui-button", { size: "small", tone: "danger", emphasis: "low" }, ["Stop"], { press: () => void stopScan() })] : []),
    ...(s ? [scanBadge(s, running)] : []),
  ]);
}

function shapeBar(): ElementNode {
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-chip", { selected: shape === "graph", label: "Graph" }, [], { press: () => { shape = "graph"; render(); } }),
    el("ui-chip", { selected: shape === "table", label: "Table" }, [], { press: () => { shape = "table"; render(); } }),
    ...(focus ? [el("ui-chip", { selected: true, label: `Focus: ${plain(focus)} ✕` }, [], { press: () => { focus = null; render(); } })] : []),
    el("ui-button", { size: "small", emphasis: "low" }, ["Copy as Mermaid…"], { press: () => { mermaidOpen = true; render(); } }),
  ]);
}

/** The table shape: the services, then who calls whom. */
function tableView(c: Extract<Connections, { state: "available" }>, shared: Set<string>): Child[] {
  const callers = new Map<string, Set<string>>();
  for (const l of c.links) callers.set(l.to, (callers.get(l.to) ?? new Set()).add(l.from));
  const out: Child[] = [el("ui-heading", { level: 3 }, ["Services"])];
  for (const svc of c.services) out.push(serviceRow(svc, shared.has(svc.name) ? (callers.get(svc.name)?.size ?? 0) : null));
  out.push(el("ui-heading", { level: 3 }, ["Who calls whom"]));
  if (c.links.length === 0) out.push(el("ui-empty", { title: "No link known", text: "Nothing in the compose configuration names another service. Run a scan while the app is in use to see the links it makes." }));
  out.push(...c.links.map(linkRow), el("ui-text", { size: "small" }, ["Only service names, ports and variable names are kept, never a value. A link nobody used during a scan is not seen."]));
  return out;
}

function connectionsView(): Child[] {
  if (!connections) return [el("ui-spinner", { label: "Reading the compose configuration" })];
  if (connections.state !== "available") return [el("ui-text", { tone: "danger" }, [plain(connections.message)]), ...(connections.state === "missing" ? missingLinks(connections.message) : [])];
  const out: Child[] = [];
  if (connections.projects.length > 1) {
    out.push(el("ui-row", { gap: 2, align: "center", wrap: true }, connections.projects.map((p) => el("ui-chip", { selected: p === project, label: plain(p) }, [], { press: () => { project = p; void refresh(); } }))));
  }
  for (const note of connections.notes) out.push(el("ui-text", { size: "small", tone: "warning" }, [plain(note)]));
  if (!connections.project) return out;
  const s = connections.scan;
  out.push(scanBar(s));
  if (s?.message) out.push(el("ui-text", { size: "small", tone: "danger" }, [plain(s.message)]));
  for (const note of s?.notes ?? []) out.push(el("ui-text", { size: "small" }, [plain(note)]));
  const shared = sharedServices(connections.links, settings.sharedCallers);
  out.push(shapeBar());
  if (mermaidOpen) out.push(mermaidDialog(mermaid(connections.services.map((x) => x.name), connections.links)));
  if (shape === "graph") return [...out, graphView(connections.services, connections.links, shared)];
  return [...out, ...tableView(connections, shared)];
}

const VIEWS: Record<Tab, () => Child[]> = { files: filesView, containers: containersView, connections: connectionsView };

function render(): void {
  const chips = (["files", "containers", "connections"] as const).map((key) =>
    el("ui-chip", { selected: tab === key, label: key[0]!.toUpperCase() + key.slice(1) }, [], { press: () => { tab = key; void refresh(); } }),
  );
  const head = el("ui-row", { gap: 3, align: "center", wrap: true }, [
    el("ui-heading", { level: 1 }, ["Docker"]),
    ...chips,
    el("ui-button", { size: "small", emphasis: "low", disabled: busy }, [busy ? "Reading…" : "Read again"], { press: () => void refresh() }),
    ...engineButton(),
  ]);
  const body = VIEWS[tab]();
  const main: Child[] = [];
  if (confirmStop) main.push(confirmStopDialog());
  if (error) main.push(errorView(error));
  if (engineNote) main.push(el("ui-text", { size: "small" }, [engineNote]));
  main.push(...body);
  const content: Child = tab === "containers" && logsOf
    ? el("ui-splitter", { label: "Containers and log", value: 55, min: 30, max: 75 }, [
        el("ui-scroll", { label: "Containers" }, [el("ui-stack", { gap: 2, pad: 3 }, main)]),
        el("ui-scroll", { label: "Log" }, [el("ui-stack", { gap: 0, pad: 3 }, logsView())]),
      ])
    : el("ui-scroll", { label: "Docker" }, [el("ui-stack", { gap: 2, pad: 3 }, main)]);
  const next = el("ui-stack", { gap: 2, pad: 3 }, [head, content]);
  if (rootNode) send(remove(ROOT_ID, 0), insert(ROOT_ID, 0, next));
  else send(insert(ROOT_ID, 0, next));
  rootNode = next;
}

onInit(async () => {
  render();
  try {
    settings = await call<Settings>("settings", {});
  } catch {
    // The defaults stand.
  }
  // One after the other: a read that works must not wipe the error of the one before it.
  await guard(readFiles);
  await refresh();
});

onVisibilityChange((visible) => {
  shown = visible;
  if (visible) void refresh();
  else if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
});
