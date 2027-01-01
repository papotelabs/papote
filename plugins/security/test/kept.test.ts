// What the Security tab (views/tab.ts, kept.ts) keeps of what the person left: the row and the
// section in the address, "Show marked safe" and the notes' folds kept, the Mark safe dialog with
// its reason tied to its finding, and the splitter and scroll boxes named for the shell. Each
// restore test leaves the tab (its worker is stopped) and starts a new one on the same kept values.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Node } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

const scan = (id: string, label: string, more: Obj = {}): Obj => ({ id, label, on: true, state: "done", fresh: true, ...more });

let answer: Obj;
let shell: FakeShell;

function fixture(): Obj {
  return {
    truncated: false,
    notes: ["Semgrep could not start: busy."],
    checks: { state: "done" },
    scans: [scan("gitleaks", "Gitleaks"), scan("dependencies", "The Rust and JavaScript audits", { findings: 1 }), scan("semgrep", "Semgrep")],
    findings: [
      { id: "aaaaaaaaaaaaaaaa", kind: "committed", path: "config/.env", what: "credential file", foundBy: ["plugin"] },
      { id: "cccccccccccccccc", kind: "token", path: "docs/x.md", line: 1, what: "AWS key", foundBy: ["plugin"], accepted: { rule: "id", reason: "documented example", by: "person" } },
      { id: "dddddddddddddddd", kind: "dependency", path: "Cargo.lock", what: "RUSTSEC-1", severity: "high", foundBy: ["dependencies"] },
    ],
  };
}

async function open(query: Record<string, string> = {}, kept = new Map<string, unknown>()): Promise<void> {
  shell = new FakeShell({ findings: () => answer, allow: () => ({}) });
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.initAt(query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Leaves the tab and opens it again on what it kept, at the address `query`. */
async function reopen(query: Record<string, string> = {}): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
  await open(query, new Map(shell.kept));
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const lastQuery = (): unknown => (shell.sent("navigate").at(-1) as { query?: unknown } | undefined)?.query;
const form = (): Node => shell.one("ui-form-dialog");
const openMark = (): Promise<void> => act(shell.all("ui-button").find((n) => shell.textOf(n) === "Mark safe…") as Node, "press");

beforeEach(() => {
  answer = fixture();
});

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the address", () => {
  it("says the row and the section shown, and the tab opens on them", async () => {
    await open();
    await act(shell.one("ui-item-list"), "select", { key: "dependencies", selected: ["dependencies"] });
    expect(lastQuery()).toEqual({ scanner: "dependencies" });
    await act(shell.find("ui-chip", (n) => String(n.props.label).startsWith("Code")), "press");
    expect(lastQuery()).toEqual({ scanner: "dependencies", section: "code" });
    await reopen({ scanner: "dependencies", section: "dependencies" });
    expect(shell.one("ui-item-list").props.selected).toEqual(["dependencies"]);
    expect(shell.find("ui-chip", (n) => n.props.selected === true).props.label).toBe("Dependencies 1");
    expect(shell.text()).toContain("RUSTSEC-1");
  });

  it("falls back to All scanners and Secrets from a scanner or section not there", async () => {
    await open({ scanner: "gone", section: "nonsense" });
    expect(shell.one("ui-item-list").props.selected).toEqual(["all"]);
    expect(String(shell.find("ui-chip", (n) => n.props.selected === true).props.label)).toMatch(/^Secrets/);
  });

  it("follows Back and links", async () => {
    await open();
    shell.address({ scanner: "gitleaks" });
    await shell.settle();
    expect(shell.one("ui-item-list").props.selected).toEqual(["gitleaks"]);
  });
});

describe("the choices kept", () => {
  it("brings back Show marked safe, and a scanner's notes as folded", async () => {
    await open();
    expect(shell.text()).not.toContain("AWS key");
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    const notes = shell.one("ui-disclosure");
    await act(notes, "toggle", { open: true });
    await reopen();
    expect(shell.one("ui-checkbox").props.checked).toBe(true);
    expect(shell.text()).toContain("AWS key");
    expect(shell.one("ui-disclosure").props.open).toBe(true);
  });
});

describe("the Mark safe dialog left open", () => {
  it("comes back on its finding with its reason and choice, marking nothing, until cancelled", async () => {
    await open();
    await openMark();
    await act(shell.one("ui-radio-group"), "change", { value: "folder" });
    await act(shell.one("ui-text-area"), "input", { value: "a fixture" });
    await reopen();
    expect(shell.textOf(form())).toContain("credential file · config/.env");
    expect(shell.one("ui-text-area").props).toMatchObject({ value: "a fixture", keep: "mark.reason" });
    expect(shell.one("ui-radio-group").props.value).toBe("folder");
    expect(form().props.submitDisabled).toBe(false);
    expect(shell.calls.filter((c) => c.handler === "allow")).toEqual([]);
    await act(form(), "close", { reason: "button" });
    expect(shell.kept.has("mark.draft")).toBe(false);
    await reopen();
    expect(shell.all("ui-form-dialog")).toEqual([]);
  });

  it("is gone once marked", async () => {
    await open();
    await openMark();
    await act(shell.one("ui-text-area"), "input", { value: "a fixture" });
    await act(form(), "submit");
    expect(shell.calls.filter((c) => c.handler === "allow")).toHaveLength(1);
    await reopen();
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.kept.has("mark.draft")).toBe(false);
  });

  it("is dropped when its finding is no longer listed, or was marked safe since", async () => {
    await open({}, new Map<string, unknown>([["mark.draft", { finding: "eeeeeeeeeeeeeeee", reason: "x", wholeFolder: false }]]));
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.kept.has("mark.draft")).toBe(false);
    await open({}, new Map<string, unknown>([["mark.draft", { finding: "cccccccccccccccc", reason: "x", wholeFolder: false }]]));
    expect(shell.all("ui-form-dialog")).toEqual([]);
    await open({}, new Map<string, unknown>([["mark.draft", { finding: 3, reason: "x" }]]));
    expect(shell.all("ui-form-dialog")).toEqual([]);
  });
});

describe("what the shell keeps itself", () => {
  it("names the splitter and both scroll boxes", async () => {
    await open();
    expect(shell.one("ui-splitter").props.keep).toBe("layout");
    expect(shell.all("ui-scroll").map((n) => n.props.keep)).toEqual(["scanners", "findings"]);
  });
});
