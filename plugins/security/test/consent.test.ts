// The question before TruffleHog is turned on, in the Security tab against a stand-in shell: the
// library's confirm, its warning that the secrets found leave the machine, and its main action,
// which opens TruffleHog's own setting and never turns the scanner on.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, type Node } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

const ANSWER = {
  truncated: false,
  notes: [],
  checks: { state: "done" },
  scans: [{ id: "gitleaks", label: "Gitleaks", on: true, state: "notRun" }, { id: "trufflehog", label: "TruffleHog", on: false, state: "notRun" }],
  findings: [],
};

let shell: FakeShell;
let calls: string[];

async function start(): Promise<void> {
  calls = [];
  const answer = (handler: string) => (_args: Obj) => { calls.push(handler); return ANSWER; };
  shell = new FakeShell({ findings: answer("findings"), runAll: answer("runAll"), stop: answer("stop") });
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

/** Selects TruffleHog in the list, then presses its one Turn on…. */
async function askToTurnOn(): Promise<void> {
  await act(shell.one("ui-item-list"), "select", { key: "trufflehog", selected: ["trufflehog"] });
  const turnOn = shell.all("ui-button").filter((n) => shell.textOf(n) === "Turn on…");
  // Off with nothing listed: the one Turn on is the empty state's, not the head's too.
  expect(turnOn).toHaveLength(1);
  await act(turnOn[0] as Node, "press");
}

describe("turning TruffleHog on", () => {
  it("asks with the library's confirm, Keep it off then Open the settings, and the warning emphasised", async () => {
    await start();
    expect(shell.all("ui-confirm")).toEqual([]);
    await askToTurnOn();
    const consent = shell.one("ui-confirm");
    expect(consent.props).toMatchObject({ open: true, title: "Turn on TruffleHog?", confirmLabel: "Open the settings", cancelLabel: "Keep it off" });
    expect(String(consent.props.text)).toContain("to the service it belongs to");
    expect(shell.find("ui-text", (n) => shell.textOf(n) === "Those secrets leave this machine.").props.emphasis).toBe("high");
    // No hand-made button or link: the confirm draws both, right-aligned.
    expect(shell.all("ui-dialog")).toEqual([]);
    expect(shell.all("ui-link").map((n) => n.props.href)).not.toContain("papote:settings/plugins/security#setting-trufflehog");
  });

  it("closes on Keep it off, going nowhere", async () => {
    await start();
    await askToTurnOn();
    await act(shell.one("ui-confirm"), "close", { reason: "cancel" });
    expect(shell.all("ui-confirm")).toEqual([]);
    // Only the address moved, to the row selected: no page was opened.
    expect(shell.sent("navigate").filter((m) => m.route !== undefined)).toEqual([]);
  });

  it("opens TruffleHog's own setting and closes, without turning the scanner on", async () => {
    await start();
    await askToTurnOn();
    const before = calls.length;
    await act(shell.one("ui-confirm"), "confirm");
    expect(shell.sent("navigate").filter((m) => m.route !== undefined).map((m) => m.route)).toEqual(["papote:settings/plugins/security#setting-trufflehog"]);
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(calls.slice(before)).toEqual([]);
  });
});
