// What the QA's backend and views share: the shape of a run and a finding as the backend answers
// them, and the event a change sends every view.

export type RunState = "running" | "done" | "stopped" | "failed";
export type FindingKind = "bug" | "spec" | "ui";
export type Severity = "high" | "medium" | "low";
export type FindingState = "new" | "fixing" | "fixed" | "ignored";

/** A QA run. Times are ms since the epoch, `costMicros` millionths of a USD. */
export interface Run {
  id: string;
  startedAt: number;
  endedAt?: number;
  state: RunState;
  branch: string;
  fromCommit?: string;
  toCommit?: string;
  commits?: number;
  target: string;
  instances: number;
  costMicros?: number;
  findingIds: string[];
  /** The conversation of the automation's run, once the backend knows it. */
  conversation?: string;
  /** What the agent said at the end of a run that went well. */
  summary?: string;
  /** Why a run ended as it did, when the backend says (the agent failed, ended without end_run). */
  note?: string;
}

/** A run as `runs` lists it. */
export type RunRow = Run & { findingCount: number };

export interface Evidence {
  kind: "screenshot" | "video" | "log";
  path?: string;
  caption?: string;
  text?: string;
}

export interface ConversationRef {
  id: string;
  title: string;
}

export interface Finding {
  id: string;
  runId: string;
  kind: FindingKind;
  severity: Severity;
  title: string;
  expected: string;
  actual: string;
  steps: string[];
  specPage?: string;
  evidence: Evidence[];
  state: FindingState;
  /** The source files the finding concerns, when the agent named them. */
  files?: string[];
  fixConversation?: ConversationRef;
  /** When a run rechecked the finding and it no longer happened (ms since the epoch). */
  fixedAt?: number;
  /** The id of that run. */
  fixedInRun?: string;
  fingerprint: string;
  createdAt: number;
}

export interface Counts {
  new: number;
  fixing: number;
  fixed: number;
  ignored: number;
}

/** The backend's `overview` answer. */
export interface Overview {
  lastRun: Run | null;
  running: Run | null;
  counts: Counts;
}

/** The event every view hears after a change. */
export const CHANGED = "changed";

/** The QA tab's id (plugin.json), the first segment of its address. */
export const TAB = "qa";
