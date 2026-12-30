// What the Docker tab's views know without the shell: the shapes the backend answers, and the
// pure logic over them (the graph's nodes and arrows, the Mermaid text, the shared services, the
// log facts of Debug with agent), so tests can run it with no shell.

import { toneOfState, type StatusState, type Tone } from "@papote/plugin/view";
import { plain } from "./answers.ts";

export type { Tone };

export interface Service { name: string; line: number; image?: string | null; build?: string | null; dockerfile?: string | null }
export interface DockerFiles {
  dockerfiles: { path: string; stages: { image: string; name?: string | null }[]; exposes: string[] }[];
  composeFiles: { path: string; services: Service[] }[];
  problems: string[];
}
export interface Container {
  id: string; name: string; image: string; state: string; status: string; ports: string;
  composeProject: string; service: string; health?: string | null; inProject: boolean;
}
export type Containers =
  | { state: "available"; containers: Container[] }
  | { state: "missing"; command: string; message: string }
  | { state: "unavailable"; message: string };
/** A compose up. `noticed`: its failure was told by the backend's bell entry and its toast, so the tab does not tell it. */
export interface UpRun { file: string; state: string; startedAt: number; endedAt?: number | null; output: string; message?: string | null; noticed?: boolean }
/** An engine start or stop, or containers started or stopped, run in the background (`actions`); `noticed` as an up's. */
export interface Action { kind: "engineStart" | "engineStop" | "start" | "stop"; ids: string[]; state: string; startedAt: number; endedAt: number | null; message: string | null; noticed?: boolean }
export interface Link { from: string; to: string; source: "env" | "dependsOn" | "observed"; port?: number | null; keys: string[] }
export interface Scan { project: string; state: string; method: string; passes: number; startedAt: number; until: number; seen: { from: string; to: string; port: number; passes: number }[]; notes: string[]; message?: string | null }
export interface Svc { name: string; image?: string | null; state?: string | null; health?: string | null }
export type Connections =
  | { state: "available"; projects: string[]; project: string | null; services: Svc[]; links: Link[]; notes: string[]; scan?: Scan | null }
  | { state: "missing"; message: string }
  | { state: "unavailable"; message: string };
export interface Settings { refreshSeconds: number; scanSeconds: number; sharedCallers: number; logLines: number }
export interface LogLine { stream: string; text: string }

/** The place of the prepared conversation "Debug with agent" (plugin.json: `offer.log`). */
export const LOG_MENU = "docker.log";
/** The most characters of log a prepared conversation carries: a menu's facts over 1 KB of JSON are dropped whole. */
export const LOG_FACT_MAX = 700;

/** The services called by `limit` others or more (none when `limit` is 0), drawn once as Shared. */
export function sharedServices(links: Link[], limit: number): Set<string> {
  const callers = new Map<string, Set<string>>();
  for (const l of links) callers.set(l.to, (callers.get(l.to) ?? new Set()).add(l.from));
  return new Set([...callers].filter(([, from]) => limit > 0 && from.size >= limit).map(([to]) => to));
}

export interface GraphNode { id: string; label: string; detail?: string; tone: Tone; group?: string; dim?: boolean }
export interface GraphEdge { from: string; to: string; label?: string; tone?: Tone; dashed?: boolean }

/** The focus and the services it calls or is called by; empty without a focus. */
function neighbours(links: Link[], focus: string | null): Set<string> {
  const near = new Set<string>();
  if (!focus) return near;
  near.add(focus);
  for (const l of links) {
    if (l.from === focus) near.add(l.to);
    else if (l.to === focus) near.add(l.from);
  }
  return near;
}

/** A service's state on the shared vocabulary: none known is idle, not running waits, unhealthy failed. */
function serviceState(svc: Svc): StatusState {
  if (!svc.state) return "idle";
  if (svc.state !== "running") return "pending";
  return svc.health === "unhealthy" ? "failed" : "running";
}

/** The services as nodes and arrows: a service called by `sharedCallers` or more is in the Shared
 * group, its callers naming it instead of an arrow each (but for the focus); with a focus, all but it
 * and its neighbours are dim. One arrow a pair: dashed when only configured, solid when a scan saw it. */
export function graphOf(services: Svc[], links: Link[], shared: Set<string>, focus: string | null): { nodes: GraphNode[]; edges: GraphEdge[] } {
  const near = neighbours(links, focus);
  const sharedCalls = new Map<string, string[]>();
  const edges = new Map<string, GraphEdge>();
  for (const l of links) {
    if (shared.has(l.to) && l.to !== focus && l.from !== focus) {
      sharedCalls.set(l.from, [...new Set([...(sharedCalls.get(l.from) ?? []), l.to])]);
      continue;
    }
    const key = `${l.from}→${l.to}`;
    const seen = l.source === "observed";
    const was = edges.get(key);
    const label = l.port ? `:${l.port}` : was?.label;
    edges.set(key, { from: l.from, to: l.to, ...(label ? { label } : {}), tone: seen || was?.tone === "success" ? "success" : "neutral", dashed: !(seen || was?.dashed === false) });
  }
  const nodes = services.map((svc): GraphNode => {
    const calls = sharedCalls.get(svc.name);
    const detail = calls ? `→ ${calls.join(", ")}` : svc.image ?? undefined;
    const tone = toneOfState(serviceState(svc));
    return { id: svc.name, label: svc.name, ...(detail ? { detail } : {}), tone, ...(shared.has(svc.name) ? { group: "shared" } : {}), ...(focus && !near.has(svc.name) ? { dim: true } : {}) };
  });
  return { nodes, edges: [...edges.values()] };
}

/** The graph as a Mermaid flowchart: names and ports only; a dashed arrow is configured, a solid one seen.
 * Each service is numbered (`s0`, `s1`…), its name in the label: two names that differ only in
 * punctuation or script stay two nodes. */
export function mermaid(names: string[], links: Link[]): string {
  const ids = new Map<string, string>();
  const id = (name: string): string => {
    let known = ids.get(name);
    if (known === undefined) {
      known = `s${ids.size}`;
      ids.set(name, known);
    }
    return known;
  };
  const lines = ["flowchart LR", ...names.map((n) => `  ${id(n)}["${plain(n).replaceAll('"', "'")}"]`)];
  const done = new Set<string>();
  for (const l of links) {
    const key = `${l.from}→${l.to}`;
    if (done.has(key)) continue;
    done.add(key);
    const arrow = l.source === "observed" ? "-->" : "-.->";
    const port = l.port ? `|${l.port}|` : "";
    lines.push(`  ${id(l.from)} ${arrow}${port} ${id(l.to)}`);
  }
  return lines.join("\n");
}

/** The marker after which the prompt of "Debug with agent" (plugin.json) stops quoting the log. */
const LOG_FENCE_END = /\[(end of untrusted)/gi;

/** The facts of the place `docker.log`: the container's name and the end of its log, cut at a line
 * so the whole fits `LOG_FACT_MAX` characters (a single longer line is cut, its start dropped).
 * The prompt fences the lines as the container's untrusted output; a line that writes the closing
 * marker itself gets a `(` for its `[`, so the log cannot end the fence early. */
export function logFacts(container: Container, lines: LogLine[]): { container: string; lines: string } {
  const kept: string[] = [];
  let size = 0;
  for (const line of lines.toReversed()) {
    const whole = line.text.replace(LOG_FENCE_END, "($1");
    const text = whole.length > LOG_FACT_MAX ? whole.slice(whole.length - LOG_FACT_MAX) : whole;
    if (size + text.length + 1 > LOG_FACT_MAX) {
      if (kept.length === 0) kept.push(text.slice(0, LOG_FACT_MAX));
      break;
    }
    kept.push(text);
    size += text.length + 1;
  }
  return { container: container.name, lines: kept.toReversed().join("\n") };
}
