// The QA tab's data: the backend's answers checked at the boundary, the filters of the scenarios and
// of the findings, how a run's result is classified, and the small formats (cost, duration, the
// conversation's address). No drawing here.

import { workspaceLink } from "@papote/plugin/view";
import type {
  CreatedBatch, CreatedRun, Finding, FindingKind, FindingState, LastResult, RunRow, RunState, ScenarioList, ScenarioRow, Severity,
} from "../shared/types.ts";

const KINDS: readonly FindingKind[] = ["bug", "spec", "ui"];
const SEVERITIES: readonly Severity[] = ["high", "medium", "low"];
const STATES: readonly FindingState[] = ["new", "fixing", "fixed", "ignored"];
const RUN_STATES: readonly RunState[] = ["pending", "running", "done", "stopped", "failed"];

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** Whether `v[key]` is absent or satisfies `ok`. */
const optional = (v: Record<string, unknown>, key: string, ok: (x: unknown) => boolean): boolean => v[key] === undefined || ok(v[key]);
const isText = (x: unknown): boolean => typeof x === "string";
const isNumber = (x: unknown): boolean => typeof x === "number";
const isTexts = (x: unknown): boolean => Array.isArray(x) && x.every(isText);
const isRunState = (x: unknown): x is RunState => RUN_STATES.includes(x as RunState);

function isConversationRef(x: unknown): boolean {
  return isRecord(x) && typeof x.id === "string" && typeof x.title === "string";
}

/** `T` as an older backend may send it: without `knownCount`. */
type MaybeKnown<T extends { knownCount: number }> = Omit<T, "knownCount"> & { knownCount?: number };

/** `v` with `knownCount` as read: absent is 0. */
const withKnown = <T extends { knownCount: number }>(v: MaybeKnown<T>): T => ({ ...v, knownCount: v.knownCount ?? 0 }) as T;

function isLast(v: unknown): v is MaybeKnown<LastResult> {
  return isRecord(v) && typeof v.runId === "string" && isRunState(v.state) && typeof v.findingCount === "number"
    && optional(v, "knownCount", isNumber) && typeof v.startedAt === "number" && optional(v, "endedAt", isNumber);
}

function isScenarioRow(v: unknown): v is Omit<ScenarioRow, "last"> & { last: MaybeKnown<LastResult> | null } {
  return isRecord(v) && typeof v.id === "string" && typeof v.dir === "string" && typeof v.name === "string" && typeof v.script === "string"
    && isTexts(v.tags) && typeof v.goal === "string" && isTexts(v.steps) && typeof v.expected === "string"
    && typeof v.proposed === "boolean" && (v.last === null || isLast(v.last));
}

/** The `scenarios` answer, or null when it is not one. */
export function readScenarios(v: unknown): ScenarioList | null {
  if (!isRecord(v) || !Array.isArray(v.scenarios) || !Array.isArray(v.problems) || !isTexts(v.dirs)) return null;
  const problems = v.problems as unknown[];
  const rows: unknown[] = v.scenarios;
  if (!rows.every(isScenarioRow)) return null;
  if (!problems.every((p) => isRecord(p) && typeof p.file === "string" && typeof p.problem === "string")) return null;
  const scenarios = rows.map((x): ScenarioRow => ({ ...x, last: x.last === null ? null : withKnown<LastResult>(x.last) }));
  return { scenarios, dirs: v.dirs as string[], problems: problems as ScenarioList["problems"] };
}

function isRun(v: unknown): v is MaybeKnown<RunRow> {
  return isRecord(v) && typeof v.id === "string" && typeof v.scenario === "string" && typeof v.scenarioName === "string"
    && typeof v.startedAt === "number" && isRunState(v.state) && Array.isArray(v.findingIds) && typeof v.findingCount === "number"
    && optional(v, "knownCount", isNumber) && optional(v, "knownFindingIds", isTexts)
    && optional(v, "endedAt", isNumber) && optional(v, "costMicros", isNumber) && optional(v, "conversation", isConversationRef)
    && optional(v, "summary", isText) && optional(v, "note", isText) && optional(v, "branch", isText) && optional(v, "target", isText);
}

/** The runs of a `runs` answer, or null when it is not one. */
export function readRuns(v: unknown): RunRow[] | null {
  if (!isRecord(v) || !Array.isArray(v.runs)) return null;
  const runs: unknown[] = v.runs;
  return runs.every(isRun) ? runs.map((r) => withKnown<RunRow>(r)) : null;
}

function isFinding(v: unknown): v is Finding {
  return isRecord(v) && typeof v.id === "string" && typeof v.runId === "string" && typeof v.title === "string" && KINDS.includes(v.kind as FindingKind)
    && SEVERITIES.includes(v.severity as Severity) && STATES.includes(v.state as FindingState) && Array.isArray(v.steps) && Array.isArray(v.evidence)
    && optional(v, "files", isTexts) && optional(v, "fixConversation", isConversationRef)
    && optional(v, "fixedAt", isNumber) && optional(v, "fixedInRun", isText);
}

/** The findings of a `findings` answer, or null when it is not one. */
export function readFindings(v: unknown): Finding[] | null {
  if (!isRecord(v) || !Array.isArray(v.findings)) return null;
  return v.findings.every(isFinding) ? v.findings : null;
}

/** The `createRun` answer, or null when it is not one. */
export function readCreatedRun(v: unknown): CreatedRun | null {
  if (!isRecord(v) || typeof v.runId !== "string" || typeof v.title !== "string" || typeof v.task !== "string") return null;
  return { runId: v.runId, title: v.title, task: v.task };
}

/** The `createBatch` answer, or null when it is not one (no run id, or not one per text). */
export function readCreatedBatch(v: unknown): CreatedBatch | null {
  if (!isRecord(v) || !Array.isArray(v.runIds) || typeof v.title !== "string" || typeof v.task !== "string") return null;
  if (v.runIds.length === 0 || !isTexts(v.runIds)) return null;
  return { runIds: v.runIds as string[], title: v.title, task: v.task };
}

/** What a run's outcome is called: the list's badge and a run's own. `findings`: its new and known problems together. */
export type Result = { kind: "passed" | "running" | "never" | "failed"; findings: number };

/**
 * Passed (done, no finding new or known), Failed (done with findings, new or known; failed or
 * stopped), Running (pending or running), Never run (no run). `knownCount` absent counts 0.
 */
export function resultOf(run: { state: RunState; findingCount: number; knownCount?: number } | null): Result {
  if (!run) return { kind: "never", findings: 0 };
  const findings = run.findingCount + (run.knownCount ?? 0);
  if (run.state === "pending" || run.state === "running") return { kind: "running", findings };
  if (run.state === "done" && findings === 0) return { kind: "passed", findings: 0 };
  return { kind: "failed", findings };
}

/** What narrows the scenario list: some text (a name or a tag) and tags, which a scenario must all carry. `tagsOpen`: the tag chips show every tag, not one line of them (it narrows nothing). */
export interface ScenarioFilter {
  text: string;
  tags: ReadonlySet<string>;
  tagsOpen: boolean;
}

export const NO_SCENARIO_FILTER: ScenarioFilter = { text: "", tags: new Set(), tagsOpen: false };

/** The scenarios that pass `f`, in their order. */
export function filterScenarios<T extends { name: string; tags: readonly string[] }>(scenarios: readonly T[], f: ScenarioFilter): T[] {
  const text = f.text.trim().toLowerCase();
  return scenarios.filter((x) => {
    if (![...f.tags].every((tag) => x.tags.includes(tag))) return false;
    return text === "" || x.name.toLowerCase().includes(text) || x.tags.some((tag) => tag.toLowerCase().includes(text));
  });
}

/** Every tag of `scenarios`, once, sorted. */
export function tagsOf(scenarios: readonly { tags: readonly string[] }[]): string[] {
  return [...new Set(scenarios.flatMap((x) => x.tags))].sort((a, b) => a.localeCompare(b));
}

/** What narrows the findings table: empty sets mean every kind or severity. */
export interface Filters {
  kinds: ReadonlySet<FindingKind>;
  severities: ReadonlySet<Severity>;
  state: FindingState | "all";
  showIgnored: boolean;
}

export const NO_FILTERS: Filters = { kinds: new Set(), severities: new Set(), state: "all", showIgnored: false };

/** The findings that pass `f`; ignored ones only with `showIgnored` (or when the state filter asks for them). */
export function applyFilters(findings: readonly Finding[], f: Filters): Finding[] {
  return findings.filter((x) => {
    if (x.state === "ignored" && !f.showIgnored) return false;
    if (f.kinds.size > 0 && !f.kinds.has(x.kind)) return false;
    if (f.severities.size > 0 && !f.severities.has(x.severity)) return false;
    return f.state === "all" || x.state === f.state;
  });
}

/** `set` with `value` added or removed. */
export function toggled<T>(set: ReadonlySet<T>, value: T): Set<T> {
  const next = new Set(set);
  if (!next.delete(value)) next.add(value);
  return next;
}

/** Millionths of a USD as money in `locale`. */
export function costText(micros: number, locale: string): string {
  return new Intl.NumberFormat(locale, { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(micros / 1_000_000);
}

/** A duration in ms as `2 min 14 s`, `45 s`, `1 h 05 min`. */
export function durationText(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const [h, m, sec] = [Math.floor(total / 3600), Math.floor((total % 3600) / 60), total % 60];
  if (h > 0) return `${h} h ${String(m).padStart(2, "0")} min`;
  return m > 0 ? `${m} min ${sec} s` : `${sec} s`;
}

/** The core's view event: the workspace's conversations changed (the plugin holds `capability:conversations.read`). */
export const CONVERSATIONS_CHANGED = "conversations.changed";

/**
 * Whether a run is going on among the scenarios' last results and the runs shown: only then can a
 * conversation's change (its turn ended without end_run) change what the backend answers.
 */
export function runGoingOn(scenarios: readonly ScenarioRow[], runs: readonly RunRow[]): boolean {
  const live = (state: RunState | undefined) => state === "pending" || state === "running";
  return scenarios.some((x) => live(x.last?.state)) || runs.some((r) => live(r.state));
}

/** The address of a conversation of this workspace, `papote:?c=<id>`, as the Dashboard builds it. */
export const conversationLink = (id: string): string => workspaceLink([], { c: id });

/** The wiki page a finding names, as the Wiki plugin's link scheme writes it. */
export const specLink = (page: string): string => `wiki:${page}`;

/** The link to a file kept under .papote/qa/, as the shell's `file:` scheme writes it. */
export const evidenceLink = (path: string): string => `file:.papote/qa/${path}`;

/** The same file as a route of the Files tab, for `navigate` (a click on the screenshot itself). */
export const evidenceRoute = (path: string): string => workspaceLink(["files", ".papote", "qa", ...path.split("/").filter((p) => p !== "")]);

/** The last segment of a path. */
export const baseName = (path: string): string => path.split(/[\\/]/).pop() ?? path;

/** The steps as the numbered text Copy steps puts on the clipboard. */
export const stepsText = (steps: readonly string[]): string => steps.map((s, i) => `${i + 1}. ${s}`).join("\n");
