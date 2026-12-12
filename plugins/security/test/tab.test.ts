// The Security tab against a stand-in shell and backend: the scanners, the four sections, the
// filters, Run / Stop, and Mark safe / Take back (a reason is required; no value is ever shown).

import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Node } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

const scan = (id: string, label: string, more: Obj = {}): Obj => ({ id, label, on: false, state: "notRun", ...more });

let answer: Obj;
let shell: FakeShell;
let calls: { handler: string; args: Obj }[];

function fixture(): Obj {
  return {
    truncated: false,
    notes: ["The history was read in parts."],
    scans: [
      scan("builtin", "Leak checks", { on: true, state: "done", fresh: true, findings: 2 }),
      scan("gitleaks", "Gitleaks", { on: true }),
      scan("semgrep", "Semgrep", { on: true, state: "running", step: "scanning", says: "Reading code." }),
      scan("trufflehog", "TruffleHog"),
    ],
    findings: [
      { id: "aaaaaaaaaaaaaaaa", kind: "committed", path: "config/.env", what: "credential file", foundBy: ["builtin"], pushed: true },
      { id: "bbbbbbbbbbbbbbbb", kind: "token", path: "src/a.rs", line: 4, what: "GitHub token", foundBy: ["builtin"] },
      { id: "cccccccccccccccc", kind: "token", path: "docs/x.md", line: 1, what: "AWS key", foundBy: ["builtin"], accepted: { rule: "id", reason: "documented example", by: "person" } },
      { id: "dddddddddddddddd", kind: "dependency", path: "Cargo.lock", what: "RUSTSEC-1", severity: "high", foundBy: ["dependencies"], link: "https://example.test/x" },
    ],
  };
}

async function start(): Promise<void> {
  calls = [];
  shell = new FakeShell({
    findings: (a) => { calls.push({ handler: "findings", args: a }); return answer; },
    runAll: (a) => { calls.push({ handler: "runAll", args: a }); return answer; },
    stop: (a) => { calls.push({ handler: "stop", args: a }); return {}; },
    allow: (a) => { calls.push({ handler: "allow", args: a }); return {}; },
    revoke: (a) => { calls.push({ handler: "revoke", args: a }); return {}; },
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const button = (text: string): Node => shell.find("ui-button", (n) => shell.textOf(n) === text);
/** Presses the entry of the scans toolbar that reads `label`. */
async function tool(label: string): Promise<void> {
  const bar = shell.one("ui-page-toolbar", { label: "Scans" });
  const item = (bar.props.items as { key: string; label: string }[]).find((i) => i.label === label);
  if (!item) throw new Error(`the scans toolbar has no entry ${label}`);
  await act(bar, "press", { key: item.key });
}

beforeEach(() => {
  answer = fixture();
});

describe("the Security tab", () => {
  it("lists the scanners with their state and the open count of each section", async () => {
    await start();
    const text = shell.text();
    for (const s of ["Leak checks", "Gitleaks", "Semgrep", "TruffleHog"]) expect(text).toContain(s);
    expect(text).toContain("Now: scanning");
    expect(text).toContain("The history was read in parts.");
    expect(shell.all("ui-chip").map((n) => n.props.label)).toEqual(["Secrets 2", "Dependencies 1", "Code 0", "Infrastructure 0"]);
    expect(shell.all("ui-status").map((n) => shell.textOf(n))).toEqual(expect.arrayContaining(["done · 2", "not run", "running", "off"]));
  });

  it("shows the secrets first, hiding what is marked safe until asked", async () => {
    await start();
    expect(shell.text()).toContain("credential file");
    expect(shell.text()).not.toContain("AWS key");
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    expect(shell.text()).toContain("AWS key");
    expect(shell.text()).toContain("Marked safe: “documented example”");
  });

  it("switches section, and offers Open in Files and Read more", async () => {
    await start();
    expect(shell.all("ui-link").map((n) => n.props.href)).toContain("file:config/.env");
    await act(shell.find("ui-chip", (n) => n.props.label === "Dependencies 1"), "press");
    expect(shell.text()).toContain("RUSTSEC-1");
    expect(shell.text()).not.toContain("credential file");
    expect(shell.all("ui-link").map((n) => n.props.href)).toEqual(expect.arrayContaining(["file:Cargo.lock", "https://example.test/x"]));
  });

  it("runs one scanner with start, and Run all through its own handler", async () => {
    await start();
    await act(button("Run"), "press");
    expect(calls.at(-1)).toEqual({ handler: "findings", args: { start: ["gitleaks"] } });
    await tool("Run all (2)");
    expect(calls.at(-1)?.handler).toBe("runAll");
  });

  it("stops a running scanner, and all of them", async () => {
    await start();
    await act(button("Stop"), "press");
    expect(calls.find((c) => c.handler === "stop")?.args).toEqual({ scanners: ["semgrep"] });
    await tool("Stop all (1)");
    expect(calls.filter((c) => c.handler === "stop").at(-1)?.args).toEqual({});
  });

  it("says the scanners image is being built, with its step, and nothing when it is not", async () => {
    await start();
    expect(shell.text()).not.toContain("Building the scanners image");
    answer = { ...fixture(), image: { state: "building", step: "building the scanners image (the first time takes several minutes)", tag: "papote-security-scanners:abc" } };
    await tool("Scan again");
    expect(shell.text()).toContain("Building the scanners image… building the scanners image (the first time takes several minutes)");
    expect(shell.all("ui-spinner").map((n) => n.props.label)).toContain("Building the scanners image");
    // The scanners and the findings are still there.
    expect(shell.text()).toContain("Gitleaks");
    expect(shell.text()).toContain("credential file");
  });

  it("says why the last build of the scanners image failed", async () => {
    await start();
    answer = { ...fixture(), image: { state: "failed", message: "building the scanners image failed: boom" } };
    await tool("Scan again");
    expect(shell.text()).toContain("The scanners image could not be built: building the scanners image failed: boom");
    answer = { ...fixture(), image: { state: "weird" } };
    await tool("Scan again");
    expect(shell.text()).not.toContain("scanners image");
  });

  it("requires a reason to mark a finding safe, then sends it", async () => {
    await start();
    await act(shell.all("ui-button").find((n) => shell.textOf(n) === "Mark safe…") as Node, "press");
    const confirm = (): Node => shell.find("ui-button", (n) => shell.textOf(n) === "Mark safe" && n.props.tone === "primary");
    expect(confirm().props.disabled).toBe(true);
    await act(shell.one("ui-text-area"), "input", { value: "  a fixture  " });
    expect(confirm().props.disabled).toBe(false);
    await act(confirm(), "press");
    const allow = calls.find((c) => c.handler === "allow");
    expect(allow?.args).toMatchObject({ id: "aaaaaaaaaaaaaaaa", reason: "a fixture" });
    expect(shell.all("ui-dialog")).toEqual([]);
  });

  it("marks a whole folder when asked", async () => {
    await start();
    await act(shell.all("ui-button").find((n) => shell.textOf(n) === "Mark safe…") as Node, "press");
    await act(shell.one("ui-radio-group"), "change", { value: "folder" });
    await act(shell.one("ui-text-area"), "input", { value: "fixtures" });
    await act(shell.find("ui-button", (n) => shell.textOf(n) === "Mark safe" && n.props.tone === "primary"), "press");
    expect(calls.find((c) => c.handler === "allow")?.args).toEqual({ path: "config/", reason: "fixtures" });
  });

  it("takes a mark back by id, but not one on the line", async () => {
    await start();
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    await act(button("Take back"), "press");
    expect(calls.find((c) => c.handler === "revoke")?.args).toEqual({ id: "cccccccccccccccc" });
    answer = fixture();
    (answer.findings as Obj[])[2] = { ...(answer.findings as Obj[])[2], accepted: { rule: "line", reason: "r" } };
    await tool("Scan again");
    expect(shell.all("ui-button").filter((n) => shell.textOf(n) === "Take back")).toEqual([]);
  });

  it("asks before TruffleHog is turned on, naming what leaves the machine", async () => {
    await start();
    const turnOn = shell.all("ui-button").find((n) => shell.textOf(n) === "Turn on…") as Node;
    await act(turnOn, "press");
    expect(shell.text()).toContain("Those secrets leave this machine");
    await act(button("Keep it off"), "press");
    expect(shell.all("ui-dialog")).toEqual([]);
  });

  it("puts a scanner's notes under it without the prefix, and groups repeated ones", async () => {
    const files = Array.from({ length: 21 }, (_, i) => `plugins/p${i}/Cargo.lock`);
    answer = {
      ...fixture(),
      notes: [
        ...files.map((f) => `Gitleaks: ${f}: cargo-audit is not granted to Security`),
        "Gitleaks: already grouped (3 files: a, b, c)",
        "Git runs without your global configuration.",
      ],
    };
    await start();
    expect(shell.text()).not.toContain("Gitleaks: ");
    expect(shell.text()).not.toContain("cargo-audit");
    expect(shell.text()).toContain("Git runs without your global configuration.");
    await act(button("2 notes"), "press");
    expect(shell.text()).toContain("cargo-audit is not granted to Security — 21 files");
    expect(shell.text()).toContain("already grouped (3 files: a, b, c)");
    expect(shell.text()).toContain("plugins/p20/Cargo.lock");
    expect(shell.text().match(/cargo-audit/g)).toHaveLength(1);
    expect(shell.all("ui-text").filter((n) => n.props.tone === "warning")).toEqual([]);
  });

  it("shortens a failed scanner's message and keeps the whole text behind Show details", async () => {
    const full = `Docker could not run Semgrep's image: docker: Error response from daemon: failed to create task for container: exec: "scan": executable file not found in $PATH: unknown. ${"x".repeat(100)}\nsecond line`;
    answer = { ...fixture(), scans: [scan("semgrep", "Semgrep", { on: true, state: "failed", message: full })] };
    await start();
    const line = shell.all("ui-text").find((n) => shell.textOf(n).startsWith("Docker could not run"));
    expect(line?.props.tone).toBe("danger");
    expect(shell.textOf(line as Node).length).toBeLessThanOrEqual(140);
    expect(shell.textOf(line as Node)).toMatch(/…$/);
    expect(shell.all("ui-code")).toEqual([]);
    await act(button("Show details"), "press");
    expect(shell.textOf(shell.one("ui-code"))).toBe(full);
    await act(button("Hide details"), "press");
    expect(shell.all("ui-code")).toEqual([]);
  });

  it("collapses unprefixed notes past two", async () => {
    answer = { ...fixture(), notes: ["one a", "two b", "three c", "four d"] };
    await start();
    expect(shell.text()).toContain("two b");
    expect(shell.text()).not.toContain("three c");
    await act(button("Show 2 more"), "press");
    expect(shell.text()).toContain("four d");
    expect(shell.all("ui-text").filter((n) => n.props.tone === "warning")).toEqual([]);
  });

  it("says why when the read fails, and shows no value anywhere", async () => {
    answer = fixture();
    await start();
    expect(JSON.stringify([...shell.nodes.values()])).not.toMatch(/ghp_|AKIA/);
    shell = new FakeShell({ findings: () => { throw new Error("not a repository"); } });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init();
    await shell.settle();
    expect(shell.text()).toContain("not a repository");
  });
});
