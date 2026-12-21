// The runs and findings the tests draw from.

import type { Finding, Run } from "../shared/types.ts";

export const lastRun: Run = {
  id: "r_2", startedAt: Date.UTC(2026, 11, 20, 9, 42), endedAt: Date.UTC(2026, 11, 20, 10, 5), state: "done", branch: "dev",
  fromCommit: "a1b2c3d4e5f6", toCommit: "f6e5d4c3b2a1", commits: 12, target: "web", instances: 2, costMicros: 1_230_000, findingIds: ["f_1", "f_2", "f_3"],
};
export const oldRun: Run = {
  id: "r_1", startedAt: Date.UTC(2026, 11, 18, 8, 0), endedAt: Date.UTC(2026, 11, 18, 8, 30), state: "stopped", branch: "dev",
  target: "web", instances: 1, findingIds: ["f_4"],
};
export const runningRun: Run = {
  id: "r_3", startedAt: Date.UTC(2026, 11, 21, 7, 0), state: "running", branch: "feature", target: "web", instances: 3, costMicros: 450_000, findingIds: ["f_5"],
};

const base = { runId: "r_2", expected: "The page loads.", actual: "The page stays blank.", steps: ["Open the tab", "Press Save"], evidence: [], fingerprint: "x", createdAt: 1 };

export const bug: Finding = {
  ...base, id: "f_1", kind: "bug", severity: "high", title: "Save does nothing", state: "new", specPage: "Saving",
  evidence: [
    { kind: "screenshot", path: "shots/save.png", caption: "After the press" },
    { kind: "log", caption: "Console", text: "TypeError: x is undefined" },
  ],
};
export const spec: Finding = { ...base, id: "f_2", kind: "spec", severity: "medium", title: "Spec lacks undo", state: "fixing", fixConversation: { id: "c_9", title: "Add undo" } };
export const ui: Finding = { ...base, id: "f_3", kind: "ui", severity: "low", title: "Button is clipped", state: "new", steps: [] };
export const hidden: Finding = { ...base, id: "f_4", runId: "r_1", kind: "bug", severity: "low", title: "Old glitch", state: "ignored" };
