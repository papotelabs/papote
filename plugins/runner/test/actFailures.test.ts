// What the Runner tab tells when an action fails (views/acting.ts, failures.ts `tellFailures`): a
// danger toast per action, never text in the layout, with Retry only where trying again can help,
// which repeats the action for the scripts it failed for. A long reason is cut with "…" before the
// shell's own 200 characters.

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { toastLine } from "../views/failures.ts";
import { FakeBackend, type FakeScript } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

let shell: FakeShell;

const dev: FakeScript = { name: "dev", command: "pnpm dev", cwd: "web" };
const test: FakeScript = { name: "test", command: "cargo test" };

/** Opens the tab over `b`, its `start` failing with `refusal` while it is set. */
async function open(b: FakeBackend, refusal: { why: string | null }): Promise<void> {
  const handlers = b.handlers();
  shell = new FakeShell({ ...handlers, start: (args) => {
    if (refusal.why !== null) throw new Error(refusal.why);
    return (handlers.start as Handler)(args);
  } });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init({}, "wide");
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const failures = () => {
  expect(shell.all("ui-callout", { tone: "danger" })).toEqual([]);
  return shell.sent("toast").filter((m) => m.tone === "danger");
};
const starts = () => shell.calls.filter((c) => c.handler === "start").map((c) => c.args);
const headerAction = (label: string) => shell.find("ui-page-toolbar", (b) => ((b.props.items ?? []) as { label: string }[]).some((i) => i.label === label));
const keyOf = (bar: Node, label: string) => ((bar.props.items ?? []) as { key: string; label: string }[]).find((i) => i.label === label)?.key;

// The first import compiles the tab's module graph: done once, with a budget of its own.
beforeAll(async () => {
  await open(new FakeBackend([dev, test]), { why: null });
  shell.post({ t: "dispose" });
  await shell.settle();
}, 60_000);

// Settled, so what the view writes as it is disposed lands in its own shell, not the next test's.
afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("an action that failed", () => {
  it("is a toast with Retry, which starts the script again", async () => {
    const refusal: { why: string | null } = { why: "pnpm was not found on your PATH" };
    await open(new FakeBackend([dev, test]), refusal);
    const bar = headerAction("Start");
    await send(bar, "press", { key: keyOf(bar, "Start") });
    const [told] = failures();
    expect(told).toMatchObject({ id: "runner-tab-act-start", text: "dev did not start: pnpm was not found on your PATH", action: { label: "Retry" } });
    refusal.why = null;
    shell.post({ t: "toast-action", id: "runner-tab-act-start" });
    await shell.settle();
    expect(starts()).toEqual([{ name: "dev" }, { name: "dev" }]);
    expect(failures()).toHaveLength(1);
  });

  it("of several retries only the scripts it failed for", async () => {
    const refusal: { why: string | null } = { why: "the Runner is busy" };
    const b = new FakeBackend([dev, test]);
    await open(b, refusal);
    shell.event(shell.one("ui-list"), "select", { key: "s:test", index: 1, via: "click", mods: { ctrl: true, shift: false, alt: false }, selected: ["s:dev", "s:test"] });
    await shell.settle();
    const bar = headerAction("Start 2 scripts");
    await send(bar, "press", { key: keyOf(bar, "Start 2 scripts") });
    expect(failures()).toEqual([expect.objectContaining({
      text: "2 scripts failed. dev did not start: the Runner is busy",
      cause: "dev did not start: the Runner is busy\ntest did not start: the Runner is busy",
      action: { label: "Retry" },
    })]);
    refusal.why = null;
    shell.post({ t: "toast-action", id: "runner-tab-act-start" });
    await shell.settle();
    expect(starts().map((a) => a.name)).toEqual(["dev", "test", "dev", "test"]);
  });
});

describe("a toast's text", () => {
  it("stays whole up to 200 characters, else ends with … and never cuts a surrogate pair", () => {
    expect(toastLine("x".repeat(200))).toBe("x".repeat(200));
    expect(toastLine("x".repeat(201))).toBe(`${"x".repeat(199)}…`);
    expect(toastLine(`${"x".repeat(198)}\u{1F600}y`)).toBe(`${"x".repeat(198)}…`);
  });
});
