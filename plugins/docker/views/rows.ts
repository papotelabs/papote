// The Docker tab's rows: one container, one compose up, one service, one link. Each takes what it
// shows and the actions it offers, so none reads the tab's state. Every text from the engine or a
// file goes through `plain` first (a container's name is whatever its author chose).

import { el, type Child, type ElementNode } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import type { Container, Link, Scan, Svc, Tone, UpRun } from "./model.ts";

/** A container's colour: running is green unless unhealthy or starting, stopped ones are plain, the rest warn. */
export function stateTone(state: string, health?: string | null): Tone {
  if (state === "running") {
    if (health === "unhealthy") return "danger";
    return health === "starting" ? "warning" : "success";
  }
  return state === "exited" || state === "dead" ? "neutral" : "warning";
}

export function badge(state: string, health?: string | null): ElementNode {
  const shown = plain(state);
  return el("ui-badge", { tone: stateTone(state, health) }, [health ? `${shown} · ${plain(health)}` : shown]);
}

function runTone(state: string): Tone {
  if (state === "running") return "primary";
  return state === "done" ? "success" : "danger";
}

/** A `compose up` and the end of what it printed. */
export function upRunRow(run: UpRun): ElementNode {
  const lines = run.output.trim().split("\n").slice(-6).join("\n");
  return el("ui-stack", { gap: 1 }, [
    el("ui-row", { gap: 2, align: "center" }, [el("ui-text", { emphasis: "high" }, [`compose up ${plain(run.file)}`]), el("ui-badge", { tone: runTone(run.state) }, [plain(run.state)])]),
    ...(run.message ? [el("ui-text", { size: "small", tone: "danger" }, [plain(run.message)])] : []),
    ...(lines ? [el("ui-text", { size: "small" }, [plain(lines)])] : []),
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

export function containerRow(c: Container, a: ContainerActions): ElementNode {
  const where = c.composeProject && `${plain(c.composeProject)}/${plain(c.service)}`;
  const facts = [c.image, where, c.ports, c.status].filter(Boolean).map((x) => plain(String(x))).join(" · ");
  return el("ui-stack", { gap: 1, padBlock: 1 }, [
    el("ui-row", { gap: 2, align: "center", wrap: true }, [
      el("ui-text", { emphasis: c.inProject ? "high" : "low" }, [plain(c.name)]),
      badge(c.state, c.health),
      ...(c.inProject ? [] : [el("ui-badge", {}, ["not this workspace's"])]),
      ...containerButtons(c, a),
    ]),
    el("ui-text", { size: "small" }, [facts]),
  ]);
}

/** A service of the table: its container's state, whether it is shared, its image. */
export function serviceRow(svc: Svc, sharedBy: number | null): ElementNode {
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-text", { emphasis: "high" }, [plain(svc.name)]),
    svc.state ? badge(svc.state, svc.health) : el("ui-badge", {}, ["no container"]),
    ...(sharedBy === null ? [] : [el("ui-badge", { tone: "primary" }, [`shared · ${sharedBy} callers`])]),
    el("ui-text", { size: "small" }, [plain(svc.image ?? "")]),
  ]);
}

const SOURCE: Record<Link["source"], string> = { env: "configured (environment)", dependsOn: "depends_on", observed: "seen by the scan" };

export function linkRow(l: Link): ElementNode {
  const port = l.port ? `:${l.port}` : "";
  const keys = l.keys.length > 0 ? ` · ${l.keys.map(plain).join(", ")}` : "";
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-text", {}, [`${plain(l.from)} → ${plain(l.to)}${port}`]),
    el("ui-badge", { tone: l.source === "observed" ? "success" : "neutral" }, [SOURCE[l.source]]),
    el("ui-text", { size: "small" }, [keys]),
  ]);
}

function scanTone(state: string, running: boolean): Tone {
  if (state === "failed") return "danger";
  return running ? "primary" : "neutral";
}

export function scanBadge(s: Scan, running: boolean): ElementNode {
  const passes = `${s.passes} pass${s.passes === 1 ? "" : "es"}`;
  const method = s.method === "netns" ? " · per container" : "";
  return el("ui-badge", { tone: scanTone(s.state, running) }, [`scan ${plain(s.state)} · ${passes}${method}`]);
}
