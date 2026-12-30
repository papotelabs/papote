// A zero is claimed only once what could have found something has read the repository as it is
// now (views/model.ts `coverage`): every place of the tab (list rows, the compact select, the
// section chips, the findings' empty state, the wand's count, the state badges) follows that one
// rule, and says instead why the repository was not checked, with the way to read it.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { ALL, BUILTIN, SECTION_SOURCES, asStates, claimsZero, coverage, shownCount, type Sources } from "../views/model.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

const scan = (id: string, label: string, more: Obj = {}): Obj => ({ id, label, on: false, state: "notRun", ...more });
const done = (id: string, label: string, more: Obj = {}): Obj => scan(id, label, { on: true, state: "done", fresh: true, findings: 0, ...more });
const env = { id: "aaaaaaaaaaaaaaaa", kind: "committed", path: ".env", what: "environment file", foundBy: ["plugin"], pushed: false };

function sources(checks: string, scans: Obj[] = []): Sources {
  return asStates({ checks: { state: checks }, scans });
}

describe("whether a zero may be claimed", () => {
  it("for the leak checks, only once they are done", () => {
    const states = ["running", "done", "failed", "interrupted", "notRun", "sleeping"];
    expect(states.map((s) => claimsZero(sources(s), BUILTIN))).toEqual([false, true, false, false, false, false]);
    expect(coverage(sources("interrupted"), BUILTIN)).toEqual({ read: false, noneOn: false, unread: [{ id: BUILTIN, state: "interrupted" }] });
  });

  it("for a scanner, only once it is done at the current commit", () => {
    const states: [Obj, string | null][] = [
      [{ on: true, state: "done", fresh: true }, null],
      [{ on: true, state: "done", fresh: false }, "outOfDate"],
      [{ on: true, state: "running" }, "running"],
      [{ on: true, state: "queued" }, "queued"],
      [{ on: true, state: "interrupted" }, "interrupted"],
      [{ on: true, state: "failed" }, "failed"],
      [{ on: true, state: "stopped" }, "stopped"],
      [{ on: true, state: "unavailable" }, "unavailable"],
      [{ on: true, state: "notRun" }, "notRun"],
      [{ on: false, state: "done", fresh: true }, "off"],
    ];
    for (const [more, unread] of states) {
      const got = coverage(sources("done", [scan("gitleaks", "Gitleaks", more)]), "gitleaks");
      expect(got.read ? null : got.unread[0]?.state).toBe(unread);
    }
  });

  it("under All scanners, once the leak checks and every scanner that is on are", () => {
    const off = scan("osv", "OSV-Scanner");
    expect(claimsZero(sources("done", [done("gitleaks", "Gitleaks"), off]), ALL)).toBe(true);
    expect(claimsZero(sources("running", [done("gitleaks", "Gitleaks")]), ALL)).toBe(false);
    expect(coverage(sources("done", [done("gitleaks", "Gitleaks", { state: "interrupted" }), off]), ALL)).toMatchObject({ read: false, unread: [{ id: "gitleaks", state: "interrupted" }] });
  });

  it("for a section under All scanners, once those that can report into it are; with none on, nothing looked", () => {
    expect(SECTION_SOURCES).toEqual({
      secrets: [BUILTIN, "gitleaks", "trufflehog", "trivyImage"],
      dependencies: ["dependencies", "osv"],
      code: ["semgrep"],
      infrastructure: ["trivyConfig", "trivyImage"],
    });
    const states = sources("done", [done("gitleaks", "Gitleaks"), scan("semgrep", "Semgrep", { on: true, state: "running" }), scan("osv", "OSV-Scanner")]);
    expect(claimsZero(states, ALL, "secrets")).toBe(true);
    expect(coverage(states, ALL, "code")).toMatchObject({ read: false, noneOn: false, unread: [{ id: "semgrep", state: "running" }] });
    expect(coverage(states, ALL, "dependencies")).toEqual({ read: false, noneOn: true, unread: [] });
    // A section's scanner that is not in the answer (an older backend's) is not waited for.
    expect(claimsZero(sources("done", [done("osv", "OSV-Scanner")]), ALL, "dependencies")).toBe(true);
  });

  it("shows a count above zero always, a zero only when claimed, else none", () => {
    expect([shownCount(2, false), shownCount(0, true), shownCount(0, false)]).toEqual([2, 0, undefined]);
  });

  it("reads an unknown or missing state of the checks as not read, never as done", () => {
    expect(asStates({ checks: { state: "sleeping" }, scans: [] }).checks.state).toBe("notRun");
    expect(asStates({ scans: [] }).checks.state).toBe("notRun");
    expect(asStates({ checks: { state: "running", reading: "history", finishedAt: 5 }, scans: [] }).checks).toEqual({ state: "running", reading: "history", finishedAt: 5 });
    expect(asStates({ checks: { state: "running", reading: "elsewhere" }, scans: [] }).checks).toEqual({ state: "running" });
  });
});

let answer: Obj;
let shell: FakeShell;
let calls: { handler: string; args: Obj }[];

function base(more: Obj = {}): Obj {
  return { truncated: false, notes: [], checks: { state: "done", finishedAt: Date.UTC(2026, 11, 30, 14, 5) }, scans: [], findings: [], ...more };
}

async function start(size = "wide"): Promise<void> {
  calls = [];
  shell = new FakeShell({
    findings: (a) => { calls.push({ handler: "findings", args: a }); return answer; },
    runAll: (a) => { calls.push({ handler: "runAll", args: a }); return answer; },
    scans: () => answer,
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const select = (key: string): Promise<void> => act(shell.one("ui-item-list"), "select", { key, selected: [key] });
const chips = (): unknown[] => shell.all("ui-chip").map((n) => n.props.label);
const rows = (): string[] => shell.all("ui-list-item").map((n) => `${String(n.props.label)}: ${shell.textOf(n)}`);
const empty = (): Node => shell.one("ui-empty");
const succeeded = (): Node[] => shell.all("ui-status").filter((n) => n.props.state === "succeeded");
const wand = (): unknown => shell.one("ui-stack", { menu: "security.findings" }).props.menuContext;

beforeEach(() => {
  answer = base();
});

describe("the tab when the repository was not checked", () => {
  it("claims no zero anywhere while the leak checks were cut short, and offers Scan again", async () => {
    answer = base({ checks: { state: "interrupted" } });
    await start();
    expect(rows()).toEqual(["All scanners: ", "Leak checks: interrupted"]);
    expect(chips()).toEqual(["Secrets", "Dependencies", "Code", "Infrastructure"]);
    expect(empty().props).toMatchObject({ title: "The repository was not checked", text: "Cut short: the leak checks did not finish reading it, so an empty list does not mean it is clean." });
    expect(shell.text()).not.toContain("Nothing found here");
    expect(succeeded()).toEqual([]);
    expect(wand()).toEqual({ open: "none counted yet: not every check has read the repository as it is now" });
    const again = shell.find("ui-button", (n) => shell.textOf(n) === "Scan again" && [...shell.walk(empty().id)].includes(n));
    await act(again, "press");
    expect(calls.at(-1)).toEqual({ handler: "findings", args: { refresh: true } });
  });

  it("says why for each state of the leak checks, a spinner and no button while they read", async () => {
    const why: [Obj, string][] = [
      [{ state: "failed", message: "boom" }, "Failed: the leak checks could not read it, so an empty list does not mean it is clean."],
      [{ state: "notRun" }, "Not read yet by the leak checks, so an empty list does not mean it is clean."],
      [{ state: "sleeping" }, "Not read yet by the leak checks, so an empty list does not mean it is clean."],
      [{ state: "running", reading: "repository" }, "Being read for the first time by the leak checks: an empty list does not mean it is clean yet."],
      [{ state: "running", reading: "repository", finishedAt: 1 }, "Being read again by the leak checks: an empty list does not mean it is clean yet."],
      [{ state: "running", reading: "history", finishedAt: 1 }, "The leak checks are still reading the history: an empty list does not mean it is clean yet."],
    ];
    for (const [checks, text] of why) {
      answer = base({ checks });
      await start();
      expect(empty().props).toMatchObject({ title: "The repository was not checked", text });
      const inside = [...shell.walk(empty().id)].map((n) => n.tag);
      expect(inside.includes("ui-spinner")).toBe(checks.state === "running");
      expect(inside.includes("ui-button")).toBe(checks.state !== "running");
    }
  });

  it("claims the zeros once everything concerned has read the repository as it is now", async () => {
    answer = base({ scans: [done("gitleaks", "Gitleaks")] });
    await start();
    expect(rows()).toEqual(["All scanners: 0 findings", "Leak checks: done 0 findings", "Gitleaks: done 0 findings"]);
    expect(chips()).toEqual(["Secrets 0", "Dependencies", "Code", "Infrastructure"]);
    expect(empty().props).toMatchObject({ title: "Nothing found here" });
    expect(succeeded().length).toBe(2);
    expect(wand()).toEqual({ open: "0 open now" });
  });

  it("says no scanner for a section is on, with the way to turn them on", async () => {
    await start();
    await act(shell.find("ui-chip", (n) => n.props.label === "Dependencies"), "press");
    expect(empty().props).toMatchObject({ title: "No scanner for Dependencies is on", text: "Nothing has looked for this here: an empty list does not mean the repository is clean." });
    expect([...shell.walk(empty().id)].filter((n) => n.tag === "ui-link").map((n) => n.props.href)).toEqual(["papote:settings/plugins/security"]);
  });

  it("follows the selected scanner: its own state, Run when it has not run, a spinner while it runs", async () => {
    answer = base({
      scans: [
        scan("gitleaks", "Gitleaks", { on: true }),
        scan("semgrep", "Semgrep", { on: true, state: "running" }),
        done("osv", "OSV-Scanner", { fresh: false }),
        done("trufflehog", "TruffleHog", { state: "failed", message: "boom" }),
      ],
    });
    await start();
    expect(rows()).toEqual(["All scanners: ", "Leak checks: done 0 findings", "Gitleaks: not run", "Semgrep: running", "OSV-Scanner: out of date", "TruffleHog: failed"]);
    // Under All scanners, the Secrets section waits for those that can find secrets.
    expect(empty().props).toMatchObject({ title: "The repository was not checked" });
    expect(empty().props.text).toBe("Not read as it is now: Gitleaks (not run), TruffleHog (failed). An empty list does not mean the repository is clean.");
    expect(shell.textOf(empty())).not.toContain("Scan again");

    await select("gitleaks");
    expect(chips()).toEqual(["Secrets", "Dependencies", "Code", "Infrastructure"]);
    expect(empty().props.text).toBe("Not read yet by Gitleaks, so an empty list does not mean it is clean.");
    await act(shell.find("ui-button", (n) => shell.textOf(n) === "Run" && [...shell.walk(empty().id)].includes(n)), "press");
    expect(calls.at(-1)).toEqual({ handler: "findings", args: { start: ["gitleaks"] } });

    await select("semgrep");
    expect([...shell.walk(empty().id)].map((n) => n.tag)).toContain("ui-spinner");
    await select("osv");
    expect(empty().props.text).toBe("Out of date: OSV-Scanner read an older commit, so an empty list does not mean it is clean now.");
    expect(shell.textOf(empty())).toContain("Run again");
    await select("trufflehog");
    expect(empty().props.text).toBe("Failed: TruffleHog could not read it, so an empty list does not mean it is clean.");
  });

  it("gives the compact select no count for what has not read the repository", async () => {
    answer = base({ checks: { state: "failed", message: "boom" }, scans: [done("gitleaks", "Gitleaks", { findings: 1 })], findings: [{ ...env, id: "bbbbbbbbbbbbbbbb", foundBy: ["gitleaks"] }] });
    await start("compact");
    const options = (shell.one("ui-select", { label: "Scanners" }).props.options as { label: string }[]).map((o) => o.label);
    expect(options).toEqual(["All scanners · 1 finding", "Leak checks · failed", "Gitleaks · done · 1 finding"]);
  });

  it("lists what was found when not everything was read, and says above what was not", async () => {
    answer = base({ checks: { state: "running", reading: "repository", finishedAt: Date.UTC(2026, 11, 30, 14, 5) }, findings: [env], scans: [scan("gitleaks", "Gitleaks", { on: true })] });
    await start();
    // A count above zero is shown whatever the state.
    expect(rows()).toEqual(["All scanners: 1 finding", "Leak checks: running 1 finding", "Gitleaks: not run"]);
    expect(chips()).toEqual(["Secrets 1", "Dependencies", "Code", "Infrastructure"]);
    expect(shell.text()).toContain("environment file");
    expect(wand()).toEqual({ open: "1 open now" });
    const from = "These findings are from the read at ";
    expect(shell.text()).toContain("Not read as it is now: the leak checks (running), Gitleaks (not run).");
    expect(shell.text()).toContain(from);
    await select("plugin");
    expect(shell.text()).toContain(from);
    expect(shell.text()).not.toContain("Not read as it is now");
    await select("gitleaks");
    expect(shell.text()).not.toContain(from);
  });

  it("says the findings are from the earlier read when the checks failed after one", async () => {
    answer = base({ checks: { state: "failed", message: "git grep took longer than 11.8 s", finishedAt: Date.UTC(2026, 11, 30, 14, 5) }, findings: [env] });
    await start();
    expect(shell.text()).toContain("These findings are from the read at");
    expect(shell.text()).toContain("Leak checks could not run: git grep took longer than 11.8 s");
    answer = base({ checks: { state: "running", reading: "history", finishedAt: 1 }, findings: [env] });
    await act(shell.one("ui-page-toolbar", { label: "Scans" }), "press", { key: "again" });
    expect(shell.text()).not.toContain("These findings are from the read at");
    expect(shell.all("ui-spinner").map((n) => n.props.label).join()).toContain("reading the history");
  });
});
