// The scenarios, runs and findings the tests draw from.

import type { Finding, Run, Scenario } from "../shared/types.ts";

export const signIn: Scenario = {
  id: "sign-in", dir: "", name: "Sign in", script: "dev", tags: ["auth", "smoke"], proposed: false,
  goal: "Check that a user can sign in.", steps: ["Open the app", "Enter the password", "Submit"], expected: "The dashboard shows.",
};
export const signOut: Scenario = {
  id: "sign-out", dir: "", name: "Sign out", script: "dev", tags: ["auth"], proposed: false,
  goal: "Check that a user can sign out.", steps: ["Press Sign out"], expected: "The login page shows.",
};
export const reset: Scenario = {
  id: "reset-password", dir: "", name: "Reset password", script: "preview", tags: ["billing"], proposed: true,
  goal: "", steps: [], expected: "",
};

export const lastRun: Run = {
  id: "r_2", scenario: "sign-in", scenarioName: "Sign in", startedAt: Date.UTC(2026, 11, 20, 9, 42), endedAt: Date.UTC(2026, 11, 20, 9, 44, 14),
  state: "done", branch: "dev", target: "web", costMicros: 420_000, findingIds: ["f_1", "f_2", "f_3"],
  conversation: { id: "c_run2", title: "QA: Sign in" }, summary: "The session is lost after a reload.",
};
export const oldRun: Run = {
  id: "r_1", scenario: "sign-in", scenarioName: "Sign in", startedAt: Date.UTC(2026, 11, 18, 8, 0), endedAt: Date.UTC(2026, 11, 18, 8, 30),
  state: "stopped", findingIds: ["f_4"], note: "Stopped by the person.",
};
export const signOutRun: Run = {
  id: "r_5", scenario: "sign-out", scenarioName: "Sign out", startedAt: Date.UTC(2026, 11, 19, 8, 0), endedAt: Date.UTC(2026, 11, 19, 8, 1),
  state: "done", findingIds: [],
};
export const runningRun: Run = {
  id: "r_3", scenario: "reset-password", scenarioName: "Reset password", startedAt: Date.UTC(2026, 11, 21, 7, 0), state: "running", findingIds: [],
};

const base = { runId: "r_2", expected: "The page loads.", actual: "The page stays blank.", steps: ["Open the tab", "Press Save"], evidence: [], fingerprint: "x", createdAt: 1 };

export const bug: Finding = {
  ...base, id: "f_1", kind: "bug", severity: "high", title: "Save does nothing", state: "new", specPage: "Saving",
  evidence: [
    { kind: "screenshot", path: "runs/r_2/save.png", caption: "After the press" },
    { kind: "screenshot", path: "runs/r_2/plain.png" },
    { kind: "video", path: "runs/r_2/login.webm" },
    { kind: "log", caption: "Console", text: "TypeError: x is undefined" },
  ],
};
export const spec: Finding = { ...base, id: "f_2", kind: "spec", severity: "medium", title: "Spec lacks undo", state: "fixing", fixConversation: { id: "c_9", title: "Add undo" } };
export const ui: Finding = { ...base, id: "f_3", kind: "ui", severity: "low", title: "Button is clipped", state: "new", steps: [] };
export const hidden: Finding = { ...base, id: "f_4", runId: "r_1", kind: "bug", severity: "low", title: "Old glitch", state: "ignored" };
