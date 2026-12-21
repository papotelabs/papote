// The QA tab's data: the backend's answers checked at the boundary, the filters the findings table
// applies, and the small formats (cost, the conversation's address). No drawing here.

import { workspaceLink } from "@papote/plugin/view";
import type { Counts, Finding, FindingKind, FindingState, Overview, Run, RunRow, Severity } from "../shared/types.ts";

const KINDS: readonly FindingKind[] = ["bug", "spec", "ui"];
const SEVERITIES: readonly Severity[] = ["high", "medium", "low"];
const STATES: readonly FindingState[] = ["new", "fixing", "fixed", "ignored"];
const RUN_STATES = ["running", "done", "stopped", "failed"];

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** Whether `v[key]` is absent or satisfies `ok`. */
const optional = (v: Record<string, unknown>, key: string, ok: (x: unknown) => boolean): boolean => v[key] === undefined || ok(v[key]);
const isText = (x: unknown): boolean => typeof x === "string";
const isNumber = (x: unknown): boolean => typeof x === "number";

function isRun(v: unknown): v is Run {
  return isRecord(v) && typeof v.id === "string" && typeof v.startedAt === "number" && typeof v.state === "string" && RUN_STATES.includes(v.state)
    && typeof v.branch === "string" && typeof v.target === "string" && typeof v.instances === "number" && Array.isArray(v.findingIds)
    && optional(v, "costMicros", isNumber) && optional(v, "conversation", isText) && optional(v, "summary", isText) && optional(v, "note", isText);
}

function isConversationRef(x: unknown): boolean {
  return isRecord(x) && typeof x.id === "string" && typeof x.title === "string";
}

function isFinding(v: unknown): v is Finding {
  return isRecord(v) && typeof v.id === "string" && typeof v.title === "string" && KINDS.includes(v.kind as FindingKind)
    && SEVERITIES.includes(v.severity as Severity) && STATES.includes(v.state as FindingState) && Array.isArray(v.steps) && Array.isArray(v.evidence)
    && optional(v, "files", (x) => Array.isArray(x) && x.every(isText)) && optional(v, "fixConversation", isConversationRef)
    && optional(v, "fixedAt", isNumber) && optional(v, "fixedInRun", isText);
}

function isCounts(v: unknown): v is Counts {
  return isRecord(v) && STATES.every((s) => typeof v[s] === "number");
}

/** The `overview` answer, or null when it is not one. */
export function readOverview(v: unknown): Overview | null {
  if (!isRecord(v) || !isCounts(v.counts)) return null;
  const { lastRun, running } = v;
  if ((lastRun !== null && !isRun(lastRun)) || (running !== null && !isRun(running))) return null;
  return { lastRun, running, counts: v.counts };
}

/** The runs of a `runs` answer, or null when it is not one. */
export function readRuns(v: unknown): RunRow[] | null {
  if (!isRecord(v) || !Array.isArray(v.runs)) return null;
  const runs = v.runs as unknown[];
  return runs.every((r) => isRun(r) && typeof (r as unknown as Record<string, unknown>).findingCount === "number") ? (runs as RunRow[]) : null;
}

/** The findings of a `findings` answer, or null when it is not one. */
export function readFindings(v: unknown): Finding[] | null {
  if (!isRecord(v) || !Array.isArray(v.findings)) return null;
  return v.findings.every(isFinding) ? v.findings : null;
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

/** The address of a conversation of this workspace, `papote:?c=<id>`, as the Dashboard builds it. */
export const conversationLink = (id: string): string => workspaceLink([], { c: id });

/** The wiki page a finding names, as the Wiki plugin's link scheme writes it. */
export const specLink = (page: string): string => `wiki:${page}`;

/** The steps as the numbered text Copy steps puts on the clipboard. */
export const stepsText = (steps: readonly string[]): string => steps.map((s, i) => `${i + 1}. ${s}`).join("\n");

/** The 7 first characters of a commit's hash. */
export const shortCommit = (hash: string): string => hash.slice(0, 7);
