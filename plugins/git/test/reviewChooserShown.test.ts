// The Review pane's list for choosing, shown again (views/reviewPane.ts) against a stand-in shell and
// backend: its parts read again each time it is shown (the pane started on a review and the tab left
// it, Review something else after a mark), the kept pair read once the address names it, no review
// read on a notice while only the chooser shows, and the started reviews' counts told to the tab's
// page for choosing, once read and when it asks.

import { describe, expect, it, vi } from "vitest";
import { reviewQuery } from "../views/reviewModel.ts";
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { BRANCHES, backend } from "./reviewPaneFixtures.ts";

await preload(() => import("../views/review.ts"));

const BRANCHES_QUERY = reviewQuery({ source: { kind: "branches", base: BRANCHES.base, head: BRANCHES.head }, folder: null });
const STARTED = { state: "ok", more: false, reviews: [{ key: "branches:main...feature/x", source: BRANCHES, viewed: 1, last: { path: "src/a.rs", at: null } }] };

let shell: FakeShell;
let startedCalls = 0;

async function startPane(b: FakeBackend, kept?: unknown, query: Record<string, string> = {}): Promise<void> {
  startedCalls = 0;
  const handlers = b.handlers();
  shell = new FakeShell({ ...handlers, "review.started": (args) => { startedCalls += 1; return handlers["review.started"]!(args); } });
  if (kept !== undefined) shell.state.set("review.source", kept);
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview([], query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function moved(query: Record<string, string>): Promise<void> {
  shell.reviewContext([], query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function notice(): Promise<void> {
  shell.viewEvent("branch", null);
  await shell.settle();
}

const opens = (b: FakeBackend): unknown[] => b.reviewCalls.filter((c) => c.handler === "review.open").map((c) => c.source);
const shares = (b: FakeBackend): unknown[] => b.reviewCalls.filter((c) => c.handler === "review.share");
const lists = (): string[] => shell.all("ui-item-list").map((n) => String(n.props.label));
const texts = (): string[] => shell.all("ui-text").map((n) => shell.textOf(n));
const button = (text: string): Node => shell.byText("ui-button", text);

describe("the list for choosing, shown again", () => {
  it("reads its parts when the pane started on a review and the tab then leaves it", async () => {
    const b = backend();
    b.started = STARTED;
    await startPane(b, undefined, BRANCHES_QUERY);
    expect(startedCalls).toBe(0);
    await moved({ view: "review" });
    expect(startedCalls).toBe(1);
    expect(lists()).toContain("Started");
    expect(texts()).toContain("1 of 3 files viewed");
  });

  it("reads the started reviews again each time it is shown, a review begun since included", async () => {
    const b = backend();
    await startPane(b, undefined, BRANCHES_QUERY);
    await act(button("Review something else"), "press");
    expect(startedCalls).toBe(1);
    expect(lists()).not.toContain("Started");
    b.started = STARTED;
    await act(button("Back to the review"), "press");
    await act(button("Review something else"), "press");
    expect(startedCalls).toBe(2);
    expect(lists()).toContain("Started");
  });
});

describe("the kept pair and the notices", () => {
  it("reads the kept pair once the address names it (Continue, See diff, Back), and is its list", async () => {
    const b = backend();
    await startPane(b, { source: BRANCHES, folder: null });
    expect(opens(b)).toEqual([]);
    await moved(BRANCHES_QUERY);
    expect(opens(b)).toEqual([BRANCHES]);
    expect(shell.all("ui-spinner", { label: "Reading the review…" })).toEqual([]);
    expect(shell.all("ui-button").some((n) => shell.textOf(n) === "Review something else")).toBe(true);
  });

  it("reads no review on a notice while only the chooser shows, and reads it again on the way back to it", async () => {
    const b = backend();
    await startPane(b, { source: BRANCHES, folder: null });
    await notice();
    expect(opens(b)).toEqual([]);
    await moved(BRANCHES_QUERY);
    await act(button("Review something else"), "press");
    await notice();
    expect(opens(b)).toEqual([BRANCHES]);
    await act(button("Back to the review"), "press");
    expect(opens(b)).toEqual([BRANCHES, BRANCHES]);
    expect(texts()).toContain("1 of 3 files viewed");
  });
});

describe("the counts told to the tab's page for choosing", () => {
  it("tells the started reviews' counts once read, and again when the page asks", async () => {
    const b = backend();
    b.started = STARTED;
    await startPane(b);
    const told = { handler: "review.share", kind: "started", review: {}, filled: { "branches:main...feature/x": { total: 3, viewed: 1, edited: 1, editedPath: "src/b.rs" } } };
    expect(shares(b)).toEqual([told]);
    shell.viewEvent("review.shared", { kind: "askStarted", review: {} });
    await shell.settle();
    expect(shares(b)).toEqual([told, told]);
  });

  it("tells nothing while no count was read", async () => {
    const b = backend();
    await startPane(b);
    shell.viewEvent("review.shared", { kind: "askStarted", review: {} });
    await shell.settle();
    expect(shares(b)).toEqual([]);
  });
});
