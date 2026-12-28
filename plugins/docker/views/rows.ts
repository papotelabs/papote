// The Docker tab's rows: one container, one compose up, one service, one link. Each takes what it
// shows and the actions it offers, so none reads the tab's state. Every text from the engine or a
// file goes through `plain` first (a container's name is whatever its author chose).

import { el, type Child, type ElementNode, type StatusState } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import type { Action, Container, DockerFiles, Link, Scan, Service, Svc, UpRun } from "./model.ts";
import { fileLink } from "./states.ts";

/** What a compose service is made of: its image, or the build it comes from. */
function serviceWhat(s: Service): string {
  if (s.image) return plain(s.image);
  if (!s.build) return "";
  const dockerfile = s.dockerfile ? ` (${plain(s.dockerfile)})` : "";
  return `built from ${plain(s.build)}${dockerfile}`;
}

/** A compose file of the Files view: its quiet link and Up (`running`: its up runs now), then its services. */
export function composeRows(compose: DockerFiles["composeFiles"][number], running: boolean, busy: boolean, up: () => void): Child[] {
  const out: Child[] = [el("ui-row", { gap: 2, align: "center", wrap: true }, [
    fileLink(compose.path),
    el("ui-button", { size: "small", disabled: busy || running }, [running ? "Bringing up…" : "Up"], { press: up }),
  ])];
  for (const s of compose.services) {
    out.push(el("ui-row", { gap: 2, align: "center" }, [el("ui-text", {}, [plain(s.name)]), el("ui-text", { size: "small" }, [serviceWhat(s)])]));
  }
  return out;
}

/** A Dockerfile of the Files view: its quiet link, then its stages and the ports it exposes. */
export function dockerfileRow(file: DockerFiles["dockerfiles"][number]): ElementNode {
  const stages = file.stages.map((s) => plain(s.name ? `${s.name}: ${s.image}` : s.image)).join(" → ");
  const ports = file.exposes.length > 0 ? ` · exposes ${file.exposes.map((x) => plain(x)).join(", ")}` : "";
  return el("ui-stack", { gap: 1 }, [fileLink(file.path), el("ui-text", { size: "small" }, [`${stages}${ports}`])]);
}

/** A container's state on the shared vocabulary: running unless unhealthy (failed) or starting (pending), stopped ones are stopped, the rest wait. */
export function containerState(state: string, health?: string | null): StatusState {
  if (state === "running") {
    if (health === "unhealthy") return "failed";
    return health === "starting" ? "pending" : "running";
  }
  return state === "exited" || state === "dead" ? "stopped" : "pending";
}

export function badge(state: string, health?: string | null): ElementNode {
  const shown = plain(state);
  return el("ui-status", { state: containerState(state, health) }, [health ? `${shown} · ${plain(health)}` : shown]);
}

/** A `compose up`'s state on the shared vocabulary. */
function upState(state: string): StatusState {
  if (state === "running") return "running";
  return state === "done" ? "succeeded" : "failed";
}

/** Terminal escape sequences (CSI: `ESC [ … letter`, and lone `ESC x`), which compose's progress output is full of. */
const ESC = String.fromCodePoint(0x1b);
const ESCAPES = new RegExp(String.raw`${ESC}\[[0-9;?]*[ -/]*[@-~]|${ESC}[@-Z\\-_]`, "g");

/** The last `count` lines of a program's output, escape sequences dropped, blank lines skipped. */
export function lastLines(output: string, count: number): string[] {
  return output.replaceAll(ESCAPES, "").split(/\r?\n|\r/).filter((l) => l.trim() !== "").slice(-count);
}

/** A `compose up` and the end of what it printed, one line each. */
export function upRunRow(run: UpRun): ElementNode {
  const lines = lastLines(run.output, 6);
  return el("ui-stack", { gap: 1 }, [
    el("ui-row", { gap: 2, align: "center" }, [el("ui-text", { emphasis: "high" }, [`compose up ${plain(run.file)}`]), el("ui-status", { state: upState(run.state) }, [plain(run.state)])]),
    ...(run.message ? [el("ui-text", { size: "small", tone: "danger" }, [plain(run.message)])] : []),
    ...lines.map((line) => el("ui-text", { size: "small" }, [plain(line)])),
  ]);
}

/** An engine or containers action, run in the background: what it does or how it ended. */
export function actionRow(action: Action): ElementNode {
  const failed = action.state === "failed";
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-status", { state: upState(action.state) }, [plain(action.state)]),
    el("ui-text", { size: "small", ...(failed ? { tone: "danger" as const } : {}) }, [plain(action.message ?? "")]),
  ]);
}

export interface ContainerActions { busy: boolean; start: (id: string) => void; stop: (id: string) => void; logs: (c: Container) => void }

const ACTIVE = new Set(["running", "restarting", "paused"]);

function containerButtons(c: Container, a: ContainerActions): Child[] {
  if (!c.inProject) return [];
  const stateButton = ACTIVE.has(c.state)
    ? el("ui-button", { size: "small", emphasis: "low", disabled: a.busy }, ["Stop"], { press: () => a.stop(c.id) })
    : el("ui-button", { size: "small", emphasis: "low", disabled: a.busy }, ["Start"], { press: () => a.start(c.id) });
  return [stateButton, el("ui-button", { size: "small", emphasis: "low", disabled: a.busy }, ["Logs"], { press: () => a.logs(c) })];
}

/** The containers as a table: name, state, image, where in compose, ports, status, then the actions. */
export function containersTable(list: readonly Container[], a: ContainerActions): ElementNode {
  const columns = [
    { label: "Container" },
    { label: "State" },
    { label: "Image", hideBelow: "regular" as const },
    { label: "Compose", hideBelow: "regular" as const },
    { label: "Ports", hideBelow: "wide" as const },
    { label: "Status", hideBelow: "wide" as const },
    { label: "Actions" },
  ];
  return el("ui-table", { label: "Containers", columns }, list.map((c) => containerRow(c, a)));
}

function containerRow(c: Container, a: ContainerActions): ElementNode {
  const where = c.composeProject ? `${plain(c.composeProject)}/${plain(c.service)}` : "";
  return el("ui-table-row", {}, [
    el("ui-text", { emphasis: c.inProject ? "high" : "low" }, [plain(c.name)]),
    el("ui-row", { gap: 1, align: "center", wrap: true }, [badge(c.state, c.health), ...(c.inProject ? [] : [el("ui-badge", {}, ["not this workspace's"])])]),
    plain(String(c.image ?? "")),
    where,
    plain(String(c.ports ?? "")),
    plain(String(c.status ?? "")),
    el("ui-row", { gap: 1, align: "center" }, containerButtons(c, a)),
  ]);
}

/** The services as a table: its container's state, whether it is shared, its image. */
export function servicesTable(services: readonly Svc[], sharedBy: (name: string) => number | null): ElementNode {
  const columns = [{ label: "Service" }, { label: "State" }, { label: "Image", hideBelow: "regular" as const }];
  const rows = services.map((svc) => {
    const shared = sharedBy(svc.name);
    return el("ui-table-row", {}, [
      el("ui-text", { emphasis: "high" }, [plain(svc.name)]),
      el("ui-row", { gap: 1, align: "center", wrap: true }, [
        svc.state ? badge(svc.state, svc.health) : el("ui-badge", {}, ["no container"]),
        ...(shared === null ? [] : [el("ui-badge", { tone: "primary" }, [`shared · ${shared} callers`])]),
      ]),
      plain(svc.image ?? ""),
    ]);
  });
  return el("ui-table", { label: "Services", columns }, rows);
}

const SOURCE: Record<Link["source"], string> = { env: "configured (environment)", dependsOn: "depends_on", observed: "seen by the scan" };

/** Who calls whom as a table: the call, where it comes from, the variable names behind it. */
export function linksTable(links: readonly Link[]): ElementNode {
  const columns = [{ label: "Call" }, { label: "Source" }, { label: "Variables", hideBelow: "regular" as const }];
  const rows = links.map((l) => {
    const port = l.port ? `:${l.port}` : "";
    return el("ui-table-row", {}, [
      `${plain(l.from)} → ${plain(l.to)}${port}`,
      el("ui-badge", { tone: l.source === "observed" ? "success" : "neutral" }, [SOURCE[l.source]]),
      l.keys.map((k) => plain(k)).join(", "),
    ]);
  });
  return el("ui-table", { label: "Who calls whom", columns }, rows);
}

/** A scan's state on the shared vocabulary: failed, running while it runs, else idle. */
function scanState(state: string, running: boolean): StatusState {
  if (state === "failed") return "failed";
  return running ? "running" : "idle";
}

export function scanBadge(s: Scan, running: boolean): ElementNode {
  const passes = `${s.passes} pass${s.passes === 1 ? "" : "es"}`;
  const method = s.method === "netns" ? " · per container" : "";
  return el("ui-status", { state: scanState(s.state, running) }, [`scan ${plain(s.state)} · ${passes}${method}`]);
}
