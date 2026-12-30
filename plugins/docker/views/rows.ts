// The Docker tab's rows: one container, one compose up, one service, one link. Each takes what it
// shows and the actions it offers, so none reads the tab's state. Every text from the engine or a
// file goes through `plain` first (a container's name is whatever its author chose).

import { el, type Child, type ElementNode, type StatusState } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import type { Action, Container, DockerFiles, Link, Scan, Service, Svc, UpRun } from "./model.ts";
import { fileLink } from "./states.ts";
import type { Strings } from "./strings.ts";

/** What a compose service is made of: its image, or the build it comes from. */
function serviceWhat(w: Strings, s: Service): string {
  if (s.image) return plain(s.image);
  if (!s.build) return "";
  if (s.dockerfile) return w.t("service.builtWith", { build: plain(s.build), dockerfile: plain(s.dockerfile) });
  return w.t("service.built", { build: plain(s.build) });
}

/** A compose file of the Files view: its quiet link and Up (`running`: its up runs now), then its services. */
export function composeRows(w: Strings, compose: DockerFiles["composeFiles"][number], running: boolean, busy: boolean, up: () => void): Child[] {
  const out: Child[] = [el("ui-row", { gap: 2, align: "center", wrap: true }, [
    fileLink(compose.path),
    el("ui-button", { size: "small", disabled: busy || running }, [running ? w.t("compose.upping") : w.t("compose.up")], { press: up }),
  ])];
  for (const s of compose.services) {
    out.push(el("ui-row", { gap: 2, align: "center" }, [el("ui-text", {}, [plain(s.name)]), el("ui-text", { size: "small" }, [serviceWhat(w, s)])]));
  }
  return out;
}

/** A Dockerfile of the Files view: its quiet link, then its stages and the ports it exposes. */
export function dockerfileRow(w: Strings, file: DockerFiles["dockerfiles"][number]): ElementNode {
  const stages = file.stages.map((s) => plain(s.name ? `${s.name}: ${s.image}` : s.image)).join(" → ");
  const ports = file.exposes.length > 0 ? ` · ${w.t("dockerfile.exposes", { ports: file.exposes.map((x) => plain(x)).join(", ") })}` : "";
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

/** A `compose up` and the end of what it printed, one line each, neutral: a failure's cause is told in a toast. */
export function upRunRow(w: Strings, run: UpRun): ElementNode {
  const lines = lastLines(run.output, 6);
  return el("ui-stack", { gap: 1 }, [
    el("ui-row", { gap: 2, align: "center" }, [el("ui-text", { emphasis: "high" }, [w.t("up.run", { file: plain(run.file) })]), el("ui-status", { state: upState(run.state) }, [plain(run.state)])]),
    ...lines.map((line) => el("ui-text", { size: "small" }, [plain(line)])),
  ]);
}

/** An engine or containers action, run in the background: what it does, how it ended, or, failed,
 * what it was (`what`) in a quiet row: its cause is told in a toast. */
export function actionRow(action: Action, what: string): ElementNode {
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-status", { state: upState(action.state) }, [plain(action.state)]),
    el("ui-text", { size: "small" }, [action.state === "failed" ? what : plain(action.message ?? "")]),
  ]);
}

export interface ContainerActions { busy: boolean; start: (id: string) => void; stop: (id: string) => void; logs: (c: Container) => void }

const ACTIVE = new Set(["running", "restarting", "paused"]);

function containerButtons(w: Strings, c: Container, a: ContainerActions): Child[] {
  if (!c.inProject) return [];
  const stateButton = ACTIVE.has(c.state)
    ? el("ui-button", { size: "small", emphasis: "low", disabled: a.busy }, [w.t("action.stop")], { press: () => a.stop(c.id) })
    : el("ui-button", { size: "small", emphasis: "low", disabled: a.busy }, [w.t("action.start")], { press: () => a.start(c.id) });
  return [stateButton, el("ui-button", { size: "small", emphasis: "low", disabled: a.busy }, [w.t("action.logs")], { press: () => a.logs(c) })];
}

/** The containers as a table: name, state, image, where in compose, ports, status, then the actions. */
export function containersTable(w: Strings, list: readonly Container[], a: ContainerActions): ElementNode {
  const columns = [
    { label: w.t("col.container") },
    { label: w.t("col.state") },
    { label: w.t("col.image"), hideBelow: "regular" as const },
    { label: w.t("col.compose"), hideBelow: "regular" as const },
    { label: w.t("col.ports"), hideBelow: "wide" as const },
    { label: w.t("col.status"), hideBelow: "wide" as const },
    { label: w.t("col.actions") },
  ];
  return el("ui-table", { label: w.t("containers.label"), columns }, list.map((c) => containerRow(w, c, a)));
}

function containerRow(w: Strings, c: Container, a: ContainerActions): ElementNode {
  const where = c.composeProject ? `${plain(c.composeProject)}/${plain(c.service)}` : "";
  return el("ui-table-row", {}, [
    el("ui-text", { emphasis: c.inProject ? "high" : "low" }, [plain(c.name)]),
    el("ui-row", { gap: 1, align: "center", wrap: true }, [badge(c.state, c.health), ...(c.inProject ? [] : [el("ui-badge", {}, [w.t("container.foreign")])])]),
    plain(String(c.image ?? "")),
    where,
    plain(String(c.ports ?? "")),
    plain(String(c.status ?? "")),
    el("ui-row", { gap: 1, align: "center" }, containerButtons(w, c, a)),
  ]);
}

/** The services as a table: its container's state, whether it is shared, its image. */
export function servicesTable(w: Strings, services: readonly Svc[], sharedBy: (name: string) => number | null): ElementNode {
  const columns = [{ label: w.t("col.service") }, { label: w.t("col.state") }, { label: w.t("col.image"), hideBelow: "regular" as const }];
  const rows = services.map((svc) => {
    const shared = sharedBy(svc.name);
    return el("ui-table-row", {}, [
      el("ui-text", { emphasis: "high" }, [plain(svc.name)]),
      el("ui-row", { gap: 1, align: "center", wrap: true }, [
        svc.state ? badge(svc.state, svc.health) : el("ui-badge", {}, [w.t("container.none")]),
        ...(shared === null ? [] : [el("ui-badge", { tone: "primary" }, [w.plural("service.shared", shared)])]),
      ]),
      plain(svc.image ?? ""),
    ]);
  });
  return el("ui-table", { label: w.t("conn.services"), columns }, rows);
}

const SOURCE: Record<Link["source"], "source.env" | "source.dependsOn" | "source.observed"> = { env: "source.env", dependsOn: "source.dependsOn", observed: "source.observed" };

/** Who calls whom as a table: the call, where it comes from, the variable names behind it. */
export function linksTable(w: Strings, links: readonly Link[]): ElementNode {
  const columns = [{ label: w.t("col.call") }, { label: w.t("col.source") }, { label: w.t("col.variables"), hideBelow: "regular" as const }];
  const rows = links.map((l) => {
    const port = l.port ? `:${l.port}` : "";
    return el("ui-table-row", {}, [
      `${plain(l.from)} → ${plain(l.to)}${port}`,
      el("ui-badge", { tone: l.source === "observed" ? "success" : "neutral" }, [w.t(SOURCE[l.source])]),
      l.keys.map((k) => plain(k)).join(", "),
    ]);
  });
  return el("ui-table", { label: w.t("conn.callsWhom"), columns }, rows);
}

/** A scan's state on the shared vocabulary: failed, running while it runs, else idle. */
function scanState(state: string, running: boolean): StatusState {
  if (state === "failed") return "failed";
  return running ? "running" : "idle";
}

export function scanBadge(w: Strings, s: Scan, running: boolean): ElementNode {
  const method = s.method === "netns" ? ` · ${w.t("scan.perContainer")}` : "";
  return el("ui-status", { state: scanState(s.state, running) }, [`${w.t("scan.badge", { state: plain(s.state), passes: w.plural("scan.passes", s.passes) })}${method}`]);
}
