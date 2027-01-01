// What the backend's handlers answer (backend/src/handlers.rs, workflow_handlers.rs, jobs.rs) and
// the card's data (generate.rs), with the checks the views run first: an answer may come from
// another version of the backend, and a card saved by an older one may differ. A list entry that
// does not check is dropped, not the whole answer.

import { isObject } from "@papote/plugin/view";

export type ImageState = "waiting" | "queued" | "running" | "done" | "failed" | "cancelled";
const IMAGE_STATES: readonly string[] = ["waiting", "queued", "running", "done", "failed", "cancelled"];

/** One image of a run, as `job.get` and the `jobs` event give it. */
export interface ImageSummary {
  /** `<run>-<n>`: the id `image.source` takes. */
  id: string;
  state: ImageState;
  seed: number | null;
  /** How many prompts are ahead of it in ComfyUI's queue. */
  ahead: number | null;
  startedAt: number | null;
  seconds: number | null;
  error: string | null;
  filename: string | null;
  /** The whole path on this computer, when the output folder is known. */
  path: string | null;
}

/** One run: a `generate` call, a variation's images included, or a Test. */
export interface JobSummary {
  id: string;
  created: number;
  /** The backend's clock when it answered, to time "for 12 s" without trusting the view's. */
  now: number;
  byAgent: boolean;
  title: string | null;
  workflow: string;
  workflowName: string;
  prompt: string;
  width: number | null;
  height: number | null;
  steps: number | null;
  test: boolean;
  final: boolean;
  images: ImageSummary[];
}

/** `state.read`'s answer. */
export interface ComfyState {
  up: boolean;
  address: string;
  version: string | null;
  vramTotal: number | null;
  vramFree: number | null;
  /** Why ComfyUI does not answer. */
  why: string | null;
  /** ComfyUI's run as Papote started it; null when Papote did not start it. */
  run: { id: string; state: string; live: boolean; exitCode: number | null; lastLines: string[] } | null;
  queue: { running: number; pending: number } | null;
  current: JobSummary | null;
  folder: string | null;
  found: string | null;
  command: string | null;
  startForAgents: boolean;
  startedOnce: boolean;
  workflowsOn: number;
  workflowsTotal: number;
}

export type InputKind = "text" | "integer" | "number" | "boolean";

export interface WorkflowInput {
  name: string;
  node: string;
  field: string;
  kind: InputKind;
  default: string | number | boolean | null;
  nodeClass: string;
}

/** One workflow on the Agent workflows screen. */
export interface WorkflowItem {
  id: string;
  name: string;
  description: string;
  enabled: boolean;
  builtin: boolean;
  source: string | null;
  steps: number | null;
  lastTest: { at: number; ok: boolean; seconds: number | null; message: string | null } | null;
  kept: string;
  forModel: string;
  inputs: WorkflowInput[];
  /** What ComfyUI lacks; null when it was not asked (ComfyUI is not running). */
  problems: string[] | null;
}

export interface WorkflowList {
  workflows: WorkflowItem[];
  max: number;
  comfyUp: boolean;
}

/** A graph's literal field an input may set (`workflows.literals`). */
export interface Literal {
  node: string;
  field: string;
  kind: InputKind;
  label: string;
}

/** The image card's data, fixed when the tool answered. */
export interface CardData {
  job: string;
  prompt: string;
  workflowName: string;
  width: number | null;
  height: number | null;
  steps: number | null;
  seeds: (number | null)[];
  /** What the model was answered, whole. */
  received: string;
}

const str = (v: unknown): string | null => (typeof v === "string" ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const bool = (v: unknown, fallback = false): boolean => (typeof v === "boolean" ? v : fallback);

function imageOf(v: unknown): ImageSummary | null {
  if (!isObject(v) || typeof v.id !== "string" || typeof v.state !== "string" || !IMAGE_STATES.includes(v.state)) return null;
  const file = isObject(v.file) ? v.file : {};
  return {
    id: v.id, state: v.state as ImageState, seed: num(v.seed), ahead: num(v.ahead), startedAt: num(v.startedAt),
    seconds: num(v.seconds), error: str(v.error), filename: str(file.filename), path: str(v.path),
  };
}

export function jobOf(v: unknown): JobSummary | null {
  if (!isObject(v) || typeof v.id !== "string" || typeof v.prompt !== "string" || !Array.isArray(v.images)) return null;
  return {
    id: v.id, created: num(v.created) ?? 0, now: num(v.now) ?? Date.now(), byAgent: bool(v.byAgent), title: str(v.title),
    workflow: str(v.workflow) ?? "", workflowName: str(v.workflowName) ?? str(v.workflow) ?? "", prompt: v.prompt,
    width: num(v.width), height: num(v.height), steps: num(v.steps), test: bool(v.test), final: bool(v.final),
    images: v.images.map(imageOf).filter((i): i is ImageSummary => i !== null),
  };
}

export function stateOf(v: unknown): ComfyState | null {
  if (!isObject(v) || !isObject(v.comfy) || typeof v.comfy.up !== "boolean") return null;
  const c = v.comfy;
  const r = isObject(v.run) && typeof v.run.id === "string" ? v.run : null;
  const q = isObject(v.queue) ? v.queue : null;
  const w = isObject(v.workflows) ? v.workflows : {};
  return {
    up: c.up as boolean, address: str(c.address) ?? "127.0.0.1:8188", version: str(c.version), vramTotal: num(c.vramTotal), vramFree: num(c.vramFree), why: str(c.why),
    run: r ? { id: r.id as string, state: str(r.state) ?? "", live: bool(r.live), exitCode: num(r.exitCode), lastLines: Array.isArray(r.lastLines) ? r.lastLines.filter((l): l is string => typeof l === "string") : [] } : null,
    queue: q ? { running: num(q.running) ?? 0, pending: num(q.pending) ?? 0 } : null,
    current: jobOf(v.current), folder: str(v.folder), found: str(v.found), command: str(v.command),
    startForAgents: bool(v.startForAgents, true), startedOnce: bool(v.startedOnce),
    workflowsOn: num(w.on) ?? 0, workflowsTotal: num(w.total) ?? 0,
  };
}

const KINDS: readonly string[] = ["text", "integer", "number", "boolean"];

function inputOf(v: unknown): WorkflowInput | null {
  if (!isObject(v) || typeof v.name !== "string" || typeof v.kind !== "string" || !KINDS.includes(v.kind)) return null;
  const d = v.default;
  const value = typeof d === "string" || typeof d === "number" || typeof d === "boolean" ? d : null;
  return { name: v.name, node: str(v.node) ?? "", field: str(v.field) ?? "", kind: v.kind as InputKind, default: value, nodeClass: str(v.nodeClass) ?? "" };
}

function workflowOf(v: unknown): WorkflowItem | null {
  if (!isObject(v) || typeof v.id !== "string" || typeof v.name !== "string") return null;
  const t = isObject(v.lastTest) && typeof v.lastTest.ok === "boolean" ? v.lastTest : null;
  return {
    id: v.id, name: v.name, description: str(v.description) ?? "", enabled: bool(v.enabled, true), builtin: bool(v.builtin), source: str(v.source), steps: num(v.steps),
    lastTest: t ? { at: num(t.at) ?? 0, ok: t.ok as boolean, seconds: num(t.seconds), message: str(t.message) } : null,
    kept: str(v.kept) ?? "", forModel: str(v.forModel) ?? "",
    inputs: Array.isArray(v.inputs) ? v.inputs.map(inputOf).filter((i): i is WorkflowInput => i !== null) : [],
    problems: Array.isArray(v.problems) ? v.problems.filter((p): p is string => typeof p === "string") : null,
  };
}

export function workflowListOf(v: unknown): WorkflowList | null {
  if (!isObject(v) || !Array.isArray(v.workflows)) return null;
  return { workflows: v.workflows.map(workflowOf).filter((w): w is WorkflowItem => w !== null), max: num(v.max) ?? 20, comfyUp: bool(v.comfyUp) };
}

export function literalsOf(v: unknown): Literal[] | null {
  if (!isObject(v) || !Array.isArray(v.literals)) return null;
  return v.literals.flatMap((l) => (isObject(l) && typeof l.node === "string" && typeof l.field === "string" && typeof l.kind === "string" && KINDS.includes(l.kind)
    ? [{ node: l.node, field: l.field, kind: l.kind as InputKind, label: str(l.label) ?? `${l.node} › ${l.field}` }] : []));
}

/** The card's data, or null for a card this version cannot draw. */
export function cardDataOf(v: unknown): CardData | null {
  if (!isObject(v) || typeof v.job !== "string" || typeof v.prompt !== "string") return null;
  return {
    job: v.job, prompt: v.prompt, workflowName: str(v.workflowName) ?? str(v.workflow) ?? "", width: num(v.width), height: num(v.height), steps: num(v.steps),
    seeds: Array.isArray(v.seeds) ? v.seeds.map(num) : [], received: str(v.received) ?? "",
  };
}

/** The `jobs` event's runs. */
export function jobsEventOf(v: unknown): JobSummary[] {
  if (!isObject(v) || !Array.isArray(v.jobs)) return [];
  return v.jobs.map(jobOf).filter((j): j is JobSummary => j !== null);
}
