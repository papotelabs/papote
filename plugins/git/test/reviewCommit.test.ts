// The Review screen on one commit, as the History opens it: the header reads as the commit (its
// short hash, subject, author and date, a merge or a first commit said), its message's body above
// the files, and History to go back; any other review keeps "Review" and its pair. A commit's diff
// names its left side as the commit's parent ("Nothing" for the first commit's files).

import { describe, expect, it, vi } from "vitest";
import { asReview } from "../shared/review.ts";
import { MessageFold, bodyFolds, bodyParagraphs } from "../views/reviewTitle.ts";
import { preload, type Node } from "./fakeShell.ts";
import { act, reviewOf, rowOf, sidesOf, startScreen } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const PARENT = "a".repeat(40);
const HEAD = "b".repeat(40);
const SOURCE = { kind: "branches", base: PARENT, head: HEAD };
const QUERY = { view: "review", kind: "branches", base: PARENT, head: HEAD, from: "history" };

function commit(more: Record<string, unknown> = {}): Record<string, unknown> {
  return { hash: HEAD, short: "bbbbbbb", parents: [PARENT], author: "Ada", date: "2026-11-20T10:00:00+01:00", subject: "Fix the parser", body: "It dropped the last line.", ...more };
}

async function open(more: Record<string, unknown>) {
  return startScreen([rowOf("a.ts")], { source: SOURCE, query: QUERY, more });
}

const items = (n: Node): string[] => (n.props.items as { key: string }[]).map((i) => i.key);

describe("the Review screen on one commit", () => {
  it("reads as the commit, with its body, and goes back to the History", async () => {
    const { shell } = await open({ commit: commit() });
    const head = shell.one("ui-page-header");
    expect(head.props).toMatchObject({ title: "Commit bbbbbbb", meta: "Fix the parser" });
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Ada · /);
    expect(shell.text()).toContain("It dropped the last line.");
    expect(shell.text()).not.toContain("merge commit");
    const bar = shell.one("ui-page-toolbar");
    expect(items(bar)).toEqual(["history", "refresh"]);
    await act(shell, bar, "press", { key: "history" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:git" });
  });

  it("says a merge is shown against its first parent, and a first commit against nothing", async () => {
    const merge = await open({ commit: commit({ parents: [PARENT, "c".repeat(40)], body: "" }) });
    expect(merge.shell.text()).toContain("A merge commit: shown against its first parent.");
    const first = await open({ commit: commit({ parents: [] }) });
    expect(first.shell.text()).toContain("The repository's first commit: every file is new.");
  });

  it("shows the header of a commit whose parent a shallow clone lacks, and why its changes cannot be shown, never its files", async () => {
    const message = "This clone holds only the latest commits, and the parent of bbbbbbb is not among them. To get the rest, run git fetch --unshallow in a terminal; if the history still stops here, the remote is cut too: fetch from a complete one.";
    const answer = { state: "shallow", message, commit: commit({ body: "Why it was done." }) };
    const { shell } = await startScreen([rowOf("a.ts")], { source: SOURCE, query: QUERY, handlers: { "review.open": () => answer } });
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Commit bbbbbbb", meta: "Fix the parser" });
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Ada · /);
    const text = shell.text();
    expect(text).toContain("Why it was done.");
    expect(text).toContain("This commit's changes cannot be shown: its parent was not fetched.");
    expect(text).toContain("git fetch --unshallow");
    expect(text).not.toContain("first commit");
    expect([shell.all("ui-tree"), shell.all("ui-diff")]).toEqual([[], []]);
    expect(asReview(answer)).toMatchObject({ state: "shallow", commit: { hash: HEAD } });
  });

  it("names the commit the History opened when the answer has no facts of it, and keeps Review and the pair for any other review", async () => {
    for (const more of [{}, { commit: commit({ hash: "d".repeat(40) }) }]) {
      const { shell } = await open(more);
      expect(shell.one("ui-page-header").props).toMatchObject({ title: "Commit bbbbbbb" });
      expect(items(shell.one("ui-page-toolbar"))).toEqual(["history", "refresh"]);
      const { shell: plain } = await startScreen([rowOf("a.ts")], { source: SOURCE, query: { ...QUERY, from: "" }, more });
      expect(plain.one("ui-page-header").props.title).toBe("Review");
      expect(plain.all("ui-chip").map((n) => n.props.label)).toContain("aaaaaaa ← bbbbbbb");
      expect(items(plain.one("ui-page-toolbar"))).toEqual(["refresh"]);
    }
  });

  it("labels the left side of a commit's diff as its parent, and a merge base's as the merge base", async () => {
    const { shell } = await open({ commit: commit() });
    expect(shell.one("ui-diff").props).toMatchObject({ a: { label: "Parent aaaaaaa" }, b: { label: "bbbbbbb" } });
    const { shell: plain } = await startScreen([rowOf("a.ts")], { source: SOURCE, query: { ...QUERY, from: "" } });
    expect(plain.one("ui-diff").props).toMatchObject({ a: { label: "Merge base aaaaaaa" } });
  });

  it("labels the left side of the first commit's new files Nothing", async () => {
    const added = sidesOf("b.ts", { a: { ref: "empty", path: "b.ts", size: 0 }, whitespace: "all" });
    const { shell } = await startScreen([rowOf("b.ts", "unreviewed", { letter: "A" })], { source: SOURCE, query: QUERY, more: { commit: commit({ parents: [] }) }, handlers: { "review.file": () => added } });
    expect(shell.one("ui-diff").props).toMatchObject({ a: { label: "Nothing" } });
  });

  it("keeps the body's lines and paragraphs, folds a long one behind Message, and keeps it open while the commit stays", async () => {
    const body = "* fix(files): keep the tab\n\nFollow-up to the review of #245:\n- a save that ends\n- a <b>tag</b> and **stars**\n\nPapote-Conversation: c1\nCo-authored-by: Ada <ada@example.com>";
    const { shell } = await open({ commit: commit({ body }) });
    const fold = shell.one("ui-disclosure");
    expect(fold.props).toMatchObject({ label: "Message", open: false });
    const lines = [...shell.walk(fold.id)].filter((n) => n.tag === "ui-text").map((n) => shell.textOf(n));
    expect(lines).toEqual(["* fix(files): keep the tab", "Follow-up to the review of #245:", "- a save that ends", "- a <b>tag</b> and **stars**", "Papote-Conversation: c1", "Co-authored-by: Ada <ada@example.com>"]);
    expect(shell.all("ui-markdown")).toHaveLength(0);
    await act(shell, fold, "toggle", { open: true });
    await act(shell, shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect(shell.one("ui-disclosure").props.open).toBe(true);
  });

  it("folds a long message again once a commit with a short body or none was shown in between", async () => {
    const other = "c".repeat(40);
    const next = { ...SOURCE, head: other };
    for (const body of ["", "Short."]) {
      const { shell, backend } = await open({ commit: commit({ body: "a\nb\nc" }) });
      backend.reviews.set(JSON.stringify(next), reviewOf(next, [rowOf("a.ts")], { commit: commit({ hash: other, short: "ccccccc", body }) }));
      await act(shell, shell.one("ui-disclosure"), "toggle", { open: true });
      shell.context([], { ...QUERY, head: other });
      await vi.waitFor(async () => {
        await shell.settle();
        expect(shell.one("ui-page-header").props.title).toBe("Commit ccccccc");
      });
      shell.context([], QUERY);
      await vi.waitFor(async () => {
        await shell.settle();
        expect(shell.one("ui-disclosure").props.open).toBe(false);
      });
    }
  });

  it("shows a short body as is, unfolded", async () => {
    const { shell } = await open({ commit: commit({ body: "One line.\nAnd a second." }) });
    expect(shell.all("ui-disclosure")).toHaveLength(0);
    expect(shell.text()).toContain("And a second.");
  });

  it("folds by line count or length, and folds again on another commit", () => {
    expect(bodyFolds("a\nb")).toBe(false);
    expect(bodyFolds("a\nb\nc")).toBe(true);
    expect(bodyFolds("x".repeat(161))).toBe(true);
    expect(bodyFolds("x".repeat(160) + "\n")).toBe(false);
    expect(bodyParagraphs("a  \r\nb\n \n\nc\n")).toEqual([["a", "b"], ["c"]]);
    const fold = new MessageFold();
    expect(fold.isOpen("A")).toBe(false);
    fold.set("A", true);
    expect(fold.isOpen("A")).toBe(true);
    expect(fold.isOpen("B")).toBe(false);
    fold.set("A", true);
    expect(fold.isOpen("A")).toBe(false);
  });

  it("reads the commit only when it is whole", () => {
    const base = { state: "ok", key: "k", files: [], counts: { unreviewed: 0, reviewed: 0, modified: 0 }, total: 0 };
    expect(asReview({ ...base, commit: commit({ body: 3 }) })).toMatchObject({ commit: { body: "" } });
    for (const bad of [commit({ parents: [1] }), commit({ subject: null }), "x"]) expect(asReview({ ...base, commit: bad })).not.toHaveProperty("commit");
  });
});
