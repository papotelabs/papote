// What Fix asks of an agent (views/fix.ts): which agent a finding goes to, the title and the task.
// Pure functions, no shell.

import { ASK_TITLE_MAX, PROPOSE_TASK_MAX } from "@papote/plugin/view";
import { describe, expect, it } from "vitest";
import type { Finding } from "../shared/types.ts";
import { fixAgent, fixRequest, fixTask, fixTitle, filesOf, withoutPosition } from "../views/fix.ts";
import { readFindings, readRuns } from "../views/model.ts";
import { bug, lastRun, spec, ui } from "./fixtures.ts";

const withFiles = (files: string[], more: Partial<Finding> = {}): Finding => ({ ...bug, files, ...more });

describe("the agent of a finding", () => {
  it("sends a bug in only Rust files to rust.debugger", () => {
    expect(fixAgent(withFiles(["crates/a/src/lib.rs", "b.RS"]))).toBe("rust.debugger");
  });

  it("sends a bug in only TypeScript or JavaScript files to typescript.debugger", () => {
    expect(fixAgent(withFiles(["a.ts", "b.tsx", "c.js", "d.mjs", "e.cjs"]))).toBe("typescript.debugger");
  });

  it("sends a bug in mixed, other or no files to the assistant", () => {
    expect(fixAgent(withFiles(["a.rs", "b.ts"]))).toBe("assistant");
    expect(fixAgent(withFiles(["a.py"]))).toBe("assistant");
    expect(fixAgent(withFiles(["Makefile"]))).toBe("assistant");
    expect(fixAgent(bug)).toBe("assistant");
  });

  it("reads the paths from the text when the finding names no files", () => {
    expect(fixAgent({ ...bug, actual: "It panics in src\\main.rs at line 3." })).toBe("rust.debugger");
    expect(fixAgent({ ...bug, actual: "x", steps: ["Open plugins/qa/views/tab.ts"] })).toBe("typescript.debugger");
    expect(fixAgent({ ...bug, evidence: [{ kind: "log", text: "at foo (a/b.js:1:2)" }] })).toBe("typescript.debugger");
    expect(fixAgent({ ...bug, evidence: [{ kind: "log", caption: "see lib.rs", text: "at b.ts:1" }] })).toBe("assistant");
    expect(fixAgent({ ...bug, files: [], actual: "see a.rs and a.rs" })).toBe("rust.debugger");
    expect(filesOf({ ...bug, actual: "a.rs a.rs b.rs" })).toEqual(["a.rs", "b.rs"]);
  });

  it("cuts a position and the full stops and colons after a path", () => {
    expect(withoutPosition("a/b.ts:12:3")).toBe("a/b.ts");
    expect(withoutPosition("b.ts:1.")).toBe("b.ts:1");
    expect(withoutPosition("main.rs.")).toBe("main.rs");
    expect(withoutPosition("main.rs:..:")).toBe("main.rs");
    expect(withoutPosition("a.ts:x:1")).toBe("a.ts:x");
    expect(withoutPosition("a.ts::1")).toBe("a.ts");
    expect(withoutPosition("a.ts1")).toBe("a.ts1");
    expect(withoutPosition(":1:2")).toBe("");
    expect(withoutPosition("12")).toBe("12");
    expect(withoutPosition("a.ts:１")).toBe("a.ts:１");
    expect(withoutPosition("")).toBe("");
  });

  it("cuts what the regular expressions it replaces cut", () => {
    // The former two replacements, quadratic on hostile input: the oracle for short strings only.
    const before = (t: string) => t.replace(new RegExp(String.raw`(?::\d+)+$`), "").replace(new RegExp(String.raw`[.:]+$`), "");
    const alphabet = [":", ".", "0", "9", "a", "/", "-"];
    let seed = 11;
    const next = () => (seed = (seed * 48271) % 2147483647);
    for (let n = 0; n < 5000; n++) {
      const token = Array.from({ length: next() % 12 }, () => alphabet[next() % alphabet.length]).join("");
      expect(withoutPosition(token), token).toBe(before(token));
    }
  });

  it("answers a long hostile token whole", () => {
    expect(withoutPosition(`${":1".repeat(50_000)}x`)).toBe(`${":1".repeat(50_000)}x`);
    expect(withoutPosition(`a.rs${":1".repeat(50_000)}`)).toBe("a.rs");
    expect(withoutPosition(`a${".".repeat(100_000)}`)).toBe("a");
    expect(withoutPosition(`${".".repeat(100_000)}x`)).toBe(`${".".repeat(100_000)}x`);
  });

  it("sends a spec gap and a UI problem to the assistant, whatever their files", () => {
    expect(fixAgent({ ...spec, files: ["a.rs"] })).toBe("assistant");
    expect(fixAgent({ ...ui, files: ["a.ts"] })).toBe("assistant");
  });
});

describe("the title", () => {
  it("is Fix: and the finding's title", () => {
    expect(fixTitle(bug)).toBe("Fix: Save does nothing");
  });

  it("is one line and cut to fit", () => {
    expect(fixTitle({ ...bug, title: "two\n  lines" })).toBe("Fix: two lines");
    const long = fixTitle({ ...bug, title: "x".repeat(500) });
    expect(long).toHaveLength(ASK_TITLE_MAX);
    expect(long.endsWith("…")).toBe(true);
  });
});

describe("the task", () => {
  it("holds the finding whole", () => {
    const task = fixTask({ ...bug, files: ["a.rs"] });
    for (const part of [
      "Fix this QA finding (f_1).", "Title: Save does nothing", "Kind: bug", "Severity: high", "Expected: The page loads.", "Actual: The page stays blank.",
      "Spec page: Saving", "1. Open the tab", "2. Press Save", "- a.rs", "- screenshot (After the press): runs/r_2/save.png", "- video: runs/r_2/login.webm", "paths relative to .papote/qa/",
      "TypeError: x is undefined", "smallest fix", "fails before the fix and passes after it", "Do not commit unless you are asked to.", "Finding id: f_1",
    ]) expect(task).toContain(part);
  });

  it("leaves out the sections a finding has nothing for", () => {
    const task = fixTask({ ...ui, steps: [], evidence: [] });
    expect(task).not.toContain("Steps to reproduce");
    expect(task).not.toContain("Files:");
    expect(task).not.toContain("Evidence");
    expect(task).not.toContain("Spec page");
  });

  it("asks a spec gap to decide which is wrong, and a UI problem to call the design agents", () => {
    expect(fixTask(spec)).toContain("decide whether the code or the spec is wrong, and fix that one");
    expect(fixTask(ui)).toContain("mockups.designer");
    expect(fixTask(ui)).toContain("ux agent");
  });

  it("stays within the limit, giving up the log text first", () => {
    const logs = { ...bug, evidence: [{ kind: "log" as const, text: "e".repeat(60_000) }] };
    const task = fixTask(logs);
    expect(task.length).toBeLessThanOrEqual(PROPOSE_TASK_MAX);
    expect(task).toContain("Finding id: f_1");
    const tight = fixTask({ ...logs, evidence: [], actual: "a".repeat(30_000) });
    expect(tight).toHaveLength(PROPOSE_TASK_MAX);
    const medium = fixTask({ ...bug, evidence: [{ kind: "log" as const, text: "m".repeat(60_000) }], expected: "x".repeat(17_000) });
    expect(medium.length).toBeLessThanOrEqual(PROPOSE_TASK_MAX);
  });

  it("makes the conversation to start, the agent chosen or given", () => {
    expect(fixRequest(bug)).toEqual({ agent: "assistant", task: fixTask(bug), title: "Fix: Save does nothing" });
    expect(fixRequest(bug, "rust.debugger").agent).toBe("rust.debugger");
  });
});

describe("the optional fields the backend may add", () => {
  it("reads them when they are right, and refuses an answer when one is not", () => {
    const run = { ...lastRun, conversation: { id: "c_1", title: "t" }, summary: "ok", note: "n" };
    expect(readRuns({ runs: [{ ...run, findingCount: 1 }] })).toHaveLength(1);
    expect(readRuns({ runs: [{ ...run, summary: 3, findingCount: 1 }] })).toBeNull();
    expect(readRuns({ runs: [{ ...run, conversation: "c_1", findingCount: 1 }] })).toBeNull();
    expect(readRuns({ runs: [{ ...lastRun, costMicros: "1", findingCount: 1 }] })).toBeNull();
    expect(readRuns({ runs: [{ ...lastRun, state: "pending", findingCount: 0 }] })).toHaveLength(1);
    const finding = { ...bug, files: ["a"], fixConversation: { id: "c", title: "t" }, fixedAt: 1, fixedInRun: "r" };
    expect(readFindings({ findings: [finding] })).toHaveLength(1);
    for (const bad of [{ files: "a" }, { files: [1] }, { fixConversation: { id: 1 } }, { fixedAt: "1" }, { fixedInRun: 2 }]) {
      expect(readFindings({ findings: [{ ...bug, ...bad }] })).toBeNull();
    }
  });
});
