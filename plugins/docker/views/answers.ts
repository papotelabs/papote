// The backend's answers, checked before the tab draws them: an answer of another shape (a backend
// of another version, a garbage line) becomes an error the tab shows, never a throw while drawing.
// Text shown to the person goes through `plain`: a container's name is whatever its author chose.

import { isObject as isObj } from "@papote/plugin/view";
import type {
  Action, Connections, Container, Containers, DockerFiles, Link, LogLine, Scan, Service, Settings, Svc, UpRun,
} from "./model.ts";

type Obj = Record<string, unknown>;

const str = (v: unknown, fallback = ""): string => (typeof v === "string" ? v : fallback);
const strOrNull = (v: unknown): string | null => (typeof v === "string" ? v : null);
const num = (v: unknown, fallback = 0): number => (typeof v === "number" && Number.isFinite(v) ? v : fallback);
const objs = (v: unknown): Obj[] => (Array.isArray(v) ? v.filter(isObj) : []);
const strs = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);

// Text for the screen goes through `plain` (control and bidirectional characters become a space),
// the SDK's, re-exported for the tab.
export { plain } from "@papote/plugin/view";

function asContainer(o: Obj): Container | null {
  if (typeof o.id !== "string") return null;
  return {
    id: o.id, name: str(o.name, o.id), image: str(o.image), state: str(o.state), status: str(o.status), ports: str(o.ports),
    composeProject: str(o.composeProject), service: str(o.service), health: strOrNull(o.health), inProject: o.inProject === true,
  };
}

/** `containers`' and `start`'s and `stop`'s answer. */
export function asContainers(v: unknown): Containers | null {
  if (!isObj(v)) return null;
  if (v.state === "available") {
    const containers = objs(v.containers).map(asContainer).filter((c): c is Container => c !== null);
    return { state: "available", containers };
  }
  if (v.state === "missing") return { state: "missing", command: str(v.command), message: str(v.message) };
  if (v.state === "unavailable") return { state: "unavailable", message: str(v.message) };
  return null;
}

function asService(o: Obj): Service | null {
  if (typeof o.name !== "string") return null;
  return { name: o.name, line: num(o.line), image: strOrNull(o.image), build: strOrNull(o.build), dockerfile: strOrNull(o.dockerfile) };
}

/** `files`' answer. */
export function asFiles(v: unknown): DockerFiles | null {
  if (!isObj(v)) return null;
  const dockerfiles = objs(v.dockerfiles).filter((d) => typeof d.path === "string").map((d) => ({
    path: str(d.path),
    stages: objs(d.stages).map((s) => ({ image: str(s.image), name: strOrNull(s.name) })),
    exposes: strs(d.exposes),
  }));
  const composeFiles = objs(v.composeFiles).filter((c) => typeof c.path === "string").map((c) => ({
    path: str(c.path),
    services: objs(c.services).map(asService).filter((s): s is Service => s !== null),
  }));
  return { dockerfiles, composeFiles, problems: strs(v.problems) };
}

/** One compose up: the answer of `up`. */
export function asUp(v: unknown): UpRun | null {
  if (!isObj(v) || typeof v.file !== "string") return null;
  return {
    file: v.file, state: str(v.state), startedAt: num(v.startedAt), endedAt: typeof v.endedAt === "number" ? v.endedAt : null,
    output: str(v.output), message: strOrNull(v.message), noticed: v.noticed === true,
  };
}

/** `upRuns`' answer. */
export function asUps(v: unknown): UpRun[] | null {
  if (!Array.isArray(v)) return null;
  return v.map(asUp).filter((u): u is UpRun => u !== null);
}

/** `logs`' answer: the lines. */
export function asLogLines(v: unknown): LogLine[] | null {
  if (!isObj(v) || !Array.isArray(v.lines)) return null;
  return objs(v.lines).map((l) => ({ stream: str(l.stream, "stdout"), text: str(l.text) }));
}

const SOURCES: readonly Link["source"][] = ["env", "dependsOn", "observed"];

function asLink(o: Obj): Link | null {
  if (typeof o.from !== "string" || typeof o.to !== "string") return null;
  const source = SOURCES.find((s) => s === o.source) ?? "env";
  return { from: o.from, to: o.to, source, port: typeof o.port === "number" && Number.isInteger(o.port) ? o.port : null, keys: strs(o.keys) };
}

function asScan(v: unknown): Scan | null {
  if (!isObj(v)) return null;
  return {
    project: str(v.project), state: str(v.state), method: str(v.method), passes: num(v.passes), startedAt: num(v.startedAt), until: num(v.until),
    seen: [], notes: strs(v.notes), message: strOrNull(v.message),
  };
}

/** `scanState`'s answer, with no project named: every scan. */
export function asScans(v: unknown): Scan[] | null {
  return Array.isArray(v) ? v.map(asScan).filter((s): s is Scan => s !== null) : null;
}

function asSvc(o: Obj): Svc | null {
  if (typeof o.name !== "string") return null;
  return { name: o.name, image: strOrNull(o.image), state: strOrNull(o.state), health: strOrNull(o.health) };
}

/** `connections`' answer. */
export function asConnections(v: unknown): Connections | null {
  if (!isObj(v)) return null;
  if (v.state === "available") {
    return {
      state: "available",
      projects: strs(v.projects),
      project: strOrNull(v.project),
      services: objs(v.services).map(asSvc).filter((s): s is Svc => s !== null),
      links: objs(v.links).map(asLink).filter((l): l is Link => l !== null),
      notes: strs(v.notes),
      scan: asScan(v.scan),
    };
  }
  if (v.state === "missing") return { state: "missing", message: str(v.message) };
  if (v.state === "unavailable") return { state: "unavailable", message: str(v.message) };
  return null;
}

const within = (v: unknown, min: number, max: number, fallback: number): number =>
  typeof v === "number" && Number.isFinite(v) ? Math.min(max, Math.max(min, Math.round(v))) : fallback;

/** `settings`' answer over the defaults; a refresh of 0 s would read the engine in a loop, so it has a floor. */
export function asSettings(v: unknown, defaults: Settings): Settings {
  if (!isObj(v)) return defaults;
  return {
    refreshSeconds: within(v.refreshSeconds, 2, 3600, defaults.refreshSeconds),
    scanSeconds: within(v.scanSeconds, 1, 600, defaults.scanSeconds),
    sharedCallers: within(v.sharedCallers, 0, 1000, defaults.sharedCallers),
    logLines: within(v.logLines, 1, 5000, defaults.logLines),
  };
}

const KINDS: readonly Action["kind"][] = ["engineStart", "engineStop", "start", "stop"];

/** One action: the answer of `start`, `stop`, `engineStart` and `engineStop`. */
export function asAction(v: unknown): Action | null {
  if (!isObj(v)) return null;
  const kind = KINDS.find((k) => k === v.kind);
  if (kind === undefined || typeof v.state !== "string") return null;
  return {
    kind, ids: strs(v.ids), state: v.state, startedAt: num(v.startedAt), endedAt: typeof v.endedAt === "number" ? v.endedAt : null,
    message: strOrNull(v.message), noticed: v.noticed === true,
  };
}

/** `actions`' answer. */
export function asActions(v: unknown): Action[] | null {
  if (!Array.isArray(v)) return null;
  return v.map(asAction).filter((a): a is Action => a !== null);
}
