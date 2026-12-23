// What the QA's backend and views share: scenarios, runs and findings as the backend answers them,
// the handlers' arguments, and the event a change sends every view.
//
// A scenario is a Markdown file, `.papote/qa/scenarios/<id>.md`:
//
//   ---
//   name: Sign in
//   script: dev
//   tags: [auth, smoke]
//   proposedBy: agent        # only when qa.save_scenario wrote it; dropped when the person saves it
//   ---
//   ## Goal
//   <text>
//   ## Steps
//   1. <step>
//   2. <step>
//   ## Expected
//   <text>
//
// Its id is its file name without `.md`: the name in lower case, runs of other characters made
// one `-`, at most 60 characters ([a-z0-9-], no leading or trailing `-`).
//
// Handlers the views call (backend `handle`):
//   scenarios {}                                   -> ScenarioList
//   saveScenario ScenarioInput                     -> Scenario   (creates, edits, renames; clears proposedBy)
//   deleteScenario { id }                          -> {}         (its runs and findings stay)
//   createRun { scenario: id }                     -> CreatedRun (a `pending` run, with the agent's task)
//   createBatch { scenarios: id[] }                -> CreatedBatch (one `pending` run per scenario, in that order, sharing one conversation)
//   attachConversation { runId, conversation }     -> Run        (the conversation started for it)
//   dropRun { runId }                              -> {}         (a `pending` run whose start was cancelled or failed)
//   runs { scenario?: id, limit? }                 -> { runs: RunRow[] } newest first
//   findings {}                                    -> { findings: Finding[] } newest first
//   overview {}                                    -> Overview
//   evidence { path }                              -> ImageAnswer, the `source` of a `ui-image` (path relative to .papote/qa/)
//   ignore { id, reason } / restore { id } / markFixing { id, conversation } / markFixed { id } -> Finding
//
// Agent tools: list_scenarios, save_scenario, begin_run, add_finding, end_run, last_run,
// list_findings, mark_fixed.

/** `pending`: created by the tab, its conversation started, the agent has not called begin_run yet. */
export type RunState = "pending" | "running" | "done" | "stopped" | "failed";
export type FindingKind = "bug" | "spec" | "ui";
export type Severity = "high" | "medium" | "low";
export type FindingState = "new" | "fixing" | "fixed" | "ignored";

export interface ConversationRef {
  id: string;
  title: string;
}

/** A scenario as read from its file. */
export interface Scenario {
  /** The file's name without `.md`. */
  id: string;
  name: string;
  /** The Runner script that serves the app. */
  script: string;
  tags: string[];
  goal: string;
  steps: string[];
  expected: string;
  /** Written by the QA agent (qa.save_scenario) and not saved by the person since. */
  proposed: boolean;
}

/** What the last run of a scenario says, for the list. */
export interface LastResult {
  runId: string;
  state: RunState;
  findingCount: number;
  startedAt: number;
  endedAt?: number;
}

export type ScenarioRow = Scenario & { last: LastResult | null };

/** The backend's `scenarios` answer: the scenarios by name, and the files it could not read. */
export interface ScenarioList {
  scenarios: ScenarioRow[];
  problems: { file: string; problem: string }[];
}

/** `saveScenario`'s arguments. `id`: the scenario edited (absent for a new one); a new name renames its file. */
export interface ScenarioInput {
  id?: string;
  name: string;
  script: string;
  tags: string[];
  goal: string;
  steps: string[];
  expected: string;
}

/** `createRun`'s answer: the pending run and what `startConversations` is given for it. */
export interface CreatedRun {
  runId: string;
  /** The conversation's title. */
  title: string;
  /** The whole task for `qa.tester`: the scenario, the run id, the limits. */
  task: string;
}

/** `createBatch`'s answer: a pending run for each scenario, `runIds` in the order given, and what ONE `startConversations` entry is given for all of them. */
export interface CreatedBatch {
  runIds: string[];
  /** The conversation's title. */
  title: string;
  /** The whole task for `qa.tester`: every scenario with its run id, the limits. */
  task: string;
}

/** A QA run. Times are ms since the epoch, `costMicros` millionths of a USD. */
export interface Run {
  id: string;
  /** The scenario's id, and its name when the run was created (the file may be gone since). */
  scenario: string;
  scenarioName: string;
  startedAt: number;
  endedAt?: number;
  state: RunState;
  branch?: string;
  toCommit?: string;
  /** What the agent ran and looked at (the app's address). */
  target?: string;
  costMicros?: number;
  findingIds: string[];
  conversation?: ConversationRef;
  /** What the agent said at the end (end_run's summary). */
  summary?: string;
  /** Why a run ended as it did, when the backend says (a pending run the agent never began). */
  note?: string;
}

/** A run as `runs` lists it. */
export type RunRow = Run & { findingCount: number };

export interface Evidence {
  kind: "screenshot" | "video" | "log";
  /** Relative to .papote/qa/, as `runs/<runId>/home.png`. */
  path?: string;
  caption?: string;
  text?: string;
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
  /** Runs `pending` or `running` now. */
  active: number;
  counts: Counts;
}

/** The event every view hears after a change. */
export const CHANGED = "changed";

/** The QA tab's id (plugin.json), the first segment of its address. */
export const TAB = "qa";

/** The most runs one Run all starts (`startConversations`' own limit). */
export const RUN_ALL_MAX = 10;
