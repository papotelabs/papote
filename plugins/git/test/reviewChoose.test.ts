// The list for choosing what to review, without the view (views/reviewChoose.ts): its groups and
// their order, a review under Started not listed again, worktrees with nothing to review counted and
// greyed when shown, a folder's uncommitted files opened alone, a review started listed once, the
// chips and the filter, counts git did not give said so, and the marks' keys as the backend writes them.

import { describe, expect, it } from "vitest";
import type { BranchesOk } from "../shared/branches.ts";
import type { Pull, ReviewOk, ReviewSource, StartedReview } from "../shared/review.ts";
import type { Worktrees } from "../shared/worktrees.ts";
import { chooseList, fillKeys, filledOf, keyOfSource, type ChooseData, type Filled } from "../views/reviewChoose.ts";
import { words } from "../views/strings.ts";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { review } from "./reviewPaneFixtures.ts";

const w = words("en");
const CONV_SOURCE: ReviewSource = { kind: "branches", base: "main", head: "papote/fix-runner", uncommitted: true, folder: "fix-runner" };
const PULL: Pull = { number: 12, title: "Fix the cache", author: "ana", head: "fix", base: "main", draft: true, url: "https://github.com/o/r/pull/12" };

function trees(): Worktrees {
  return {
    state: "ok",
    main: { branch: "main", head: "aaaaaaa" },
    total: 4,
    worktrees: [
      { slug: "fix-runner", path: "C:/w/fix-runner", conversation: "c1", title: "Fix the runner", branch: "papote/fix-runner", base: { branch: "main", commit: "c".repeat(40) }, ahead: 1, changed: 2 },
      { slug: "slow", path: "C:/w/slow", conversation: "c2", title: "Slow one", branch: "papote/slow", ahead: null, changed: 4 },
      { slug: "idle", path: "C:/w/idle", conversation: "c3", title: "Idle", branch: "papote/idle", base: { branch: "main", commit: "d".repeat(40) }, ahead: 0, changed: 0 },
      { slug: "topic", path: "C:/w/topic", conversation: null, title: null, branch: "topic", ahead: null, changed: 3 },
    ],
  } as unknown as Worktrees;
}

const started = (source: ReviewSource, key = keyOfSource(source), at: number | null = 1_700_000_000): StartedReview => ({ key, source, viewed: 2, last: { path: "a.ts", at } });

function data(more: Partial<ChooseData> = {}): ChooseData {
  return {
    started: { ok: true, value: { reviews: [] } },
    filled: new Map(),
    trees: { ok: true, value: trees() },
    branches: new FakeBackend().branchList as BranchesOk,
    pulls: [PULL],
    pullsWhole: true,
    main: { ok: true, value: ok({ unstaged: [{ path: "x.ts", letter: "M" }] }) },
    ...more,
  };
}

const ALL = { chip: "all", text: "", showHidden: false } as const;
const titles = (d: ChooseData, view: Parameters<typeof chooseList>[2] = ALL): Record<string, string[]> =>
  Object.fromEntries(chooseList(w, d, view).groups.map((g) => [g.group, g.choices.map((c) => c.title)]));

describe("the list for choosing what to review", () => {
  it("groups the rows in the mockup's order, and opens each at once", () => {
    expect(titles(data())).toEqual({
      conversations: ["Fix the runner", "Slow one"],
      pulls: ["#12 Fix the cache"],
      uncommitted: ["Main checkout", "Uncommitted changes · topic"],
      else: ["Compare two branches…"],
    });
    const rows = chooseList(w, data(), ALL).groups.flatMap((g) => g.choices);
    const conv = rows.find((c) => c.key === "conv:fix-runner");
    expect(conv).toMatchObject({ detail: "main ← papote/fix-runner", facts: ["1 commit · 2 uncommitted files"], open: { kind: "source", source: CONV_SOURCE, guessed: false } });
    // A count git did not give in time is said so, and a conversation with no recorded base says which one is used.
    expect(rows.find((c) => c.key === "conv:slow")?.facts).toEqual(["not counted in time · 4 uncommitted files", "main is used as the base: the conversation does not say what it started from."]);
    expect(rows.find((c) => c.key === "pr:12")).toMatchObject({ detail: "main ← fix", facts: ["by ana"], badge: { label: "Draft" }, open: { source: { kind: "pr", number: 12 } } });
    expect(rows.find((c) => c.key === "dirty:")).toMatchObject({ facts: ["1 file on main, not committed"], open: { source: { kind: "folder", base: "main" } } });
    expect(rows.find((c) => c.key === "dirty:topic")?.open).toEqual({ kind: "source", source: { kind: "folder", base: "topic", folder: "topic" }, guessed: false });
    expect(rows.find((c) => c.key === "compare")?.open).toEqual({ kind: "compare" });
  });

  it("opens a folder's uncommitted files alone: from what it has checked out, HEAD when detached", () => {
    const rowOf = (main: ChooseData["main"]) => chooseList(w, data({ main }), ALL).groups.flatMap((g) => g.choices).find((c) => c.key === "dirty:");
    const onFeature = rowOf({ ok: true, value: { ...ok({ unstaged: [{ path: "x.ts", letter: "M" }] }), branch: "feature" } });
    expect(onFeature).toMatchObject({ facts: ["1 file on feature, not committed"], open: { source: { kind: "folder", base: "feature" } } });
    const detached = rowOf({ ok: true, value: { ...ok({ unstaged: [{ path: "x.ts", letter: "M" }] }), branch: null } });
    expect(detached?.open).toEqual({ kind: "source", source: { kind: "folder", base: "HEAD" }, guessed: false });
  });

  it("lists a pull request or a conversation started under Started alone, whatever base or uncommitted files it was started with", () => {
    const pull = started({ kind: "pr", number: 12, base: "origin/dev" });
    const conversation = started({ ...CONV_SOURCE, uncommitted: false });
    const byFolder = started({ kind: "folder", base: "main", folder: "slow" });
    const d = data({ started: { ok: true, value: { reviews: [pull, conversation, byFolder] } } });
    expect(titles(d).started).toEqual(["#12 Fix the cache", "Fix the runner", "Slow one"]);
    expect([titles(d).pulls, titles(d).conversations]).toEqual([undefined, undefined]);
    expect(chooseList(w, d, ALL).counts).toEqual({ conversations: 2, pulls: 1, branches: 2 });
  });

  it("lists a review begun under Started, with what its review says, and not again in its own group", () => {
    const filled = new Map<string, Filled>([[keyOfSource(CONV_SOURCE), { total: 14, viewed: 6, edited: 1, editedPath: "scan.rs" }]]);
    const d = data({ started: { ok: true, value: { reviews: [started(CONV_SOURCE)] } }, filled });
    expect(titles(d).started).toEqual(["Fix the runner"]);
    expect(titles(d).conversations).toEqual(["Slow one"]);
    const row = chooseList(w, d, ALL).groups[0]!.choices[0]!;
    expect(row).toMatchObject({ detail: "main ← papote/fix-runner", facts: ["6 of 14 files viewed"], badge: { label: "1 edited since", tone: "warning" }, at: 1_700_000_000, family: "conversations" });
    // While its review is read, that it is counted: the marks count a file edited since as viewed.
    const reviews = { ok: true as const, value: { reviews: [started(CONV_SOURCE, undefined, null)] } };
    const counting = chooseList(w, data({ started: reviews, counting: new Set([keyOfSource(CONV_SOURCE)]) }), ALL).groups[0]!.choices[0]!;
    expect(counting.facts).toEqual(["Counting the files viewed…"]);
    // Not counted (past the ones read, or a read that failed): the marks, said as marks.
    const bare = chooseList(w, data({ started: reviews }), ALL).groups[0]!.choices[0]!;
    expect(bare.facts).toEqual(["2 files marked viewed"]);
    expect([bare.at, bare.badge]).toEqual([undefined, undefined]);
  });

  it("counts the newest started reviews, at most three, never a pull request's", () => {
    const folder = (n: number): StartedReview => started({ kind: "folder", base: "main", folder: `f${n}` });
    expect(fillKeys([started({ kind: "pr", number: 1 }), folder(1), folder(2), folder(3), folder(4)])).toEqual(["folder:f1:main", "folder:f2:main", "folder:f3:main"]);
  });

  it("leaves out of Branches a branch with no commit the base lacks, and counts it nowhere", () => {
    const ahead = (counts: Record<string, number>): ChooseData["ahead"] => ({ ok: true, value: { state: "ok", base: "main", ahead: new Map(Object.entries(counts)) } });
    const list = chooseList(w, data({ ahead: ahead({ "feature/x": 0, "origin/dev": 3 }) }), { ...ALL, chip: "branches" });
    expect(list.groups.find((g) => g.group === "branches")!.choices.map((c) => c.title)).toEqual(["origin/dev"]);
    expect([list.counts.branches, list.branchesEmpty]).toEqual([1, 1]);
    const none = chooseList(w, data({ ahead: ahead({ "feature/x": 0, "origin/dev": 0 }) }), ALL);
    expect([none.counts.branches, none.branchesUnlisted, none.branchesEmpty]).toEqual([0, 0, 2]);
    // Before they are counted, every branch is listed.
    expect(chooseList(w, data(), ALL).counts.branches).toBe(2);
  });

  it("leaves out a review with no file left, and a pull request no longer open, but keeps one the list may have cut", () => {
    const done = new Map<string, Filled>([[keyOfSource(CONV_SOURCE), { total: 3, viewed: 3, edited: 0, editedPath: null }]]);
    const closed = started({ kind: "pr", number: 99 });
    const open = started({ kind: "pr", number: 12, base: "origin/dev" });
    const d = data({ started: { ok: true, value: { reviews: [started(CONV_SOURCE), closed, open] } }, filled: done });
    expect(titles(d).started).toEqual(["#12 Fix the cache"]);
    expect(chooseList(w, d, ALL).groups[0]!.choices[0]!.detail).toBe("origin/dev ← fix");
    // The done review's conversation is back in its group.
    expect(titles(d).conversations).toEqual(["Fix the runner", "Slow one"]);
    expect(titles({ ...d, pullsWhole: false }).started).toEqual(["Pull request #99", "#12 Fix the cache"]);
    // A review of two branches is named by its pair.
    expect(titles(data({ started: { ok: true, value: { reviews: [started({ kind: "branches", base: "main", head: "feature/x" })] } } })).started).toEqual(["main ← feature/x"]);
  });

  it("counts the worktrees with nothing to review, and greys them with why when shown", () => {
    const list = chooseList(w, data(), ALL);
    expect(list.hidden).toBe(1);
    const shown = chooseList(w, data(), { ...ALL, showHidden: true }).groups.find((g) => g.group === "hidden")!.choices;
    expect(shown).toEqual([expect.objectContaining({ title: "Idle", facts: ["No changes of its own"] })]);
    expect(shown[0]!.open).toBeUndefined();
    const gone = trees();
    (gone.state === "ok" ? gone.worktrees : [])[0]!.gone = true;
    expect(chooseList(w, data({ trees: { ok: true, value: gone } }), { ...ALL, showHidden: true }).groups.find((g) => g.group === "hidden")!.choices.map((c) => c.facts)).toEqual([["Its worktree was removed"], ["No changes of its own"]]);
  });

  it("shows the branches under All only while a filter is typed, and each chip its own rows", () => {
    expect(titles(data()).branches).toBeUndefined();
    expect(titles(data(), { ...ALL, chip: "branches" }).branches).toEqual(["feature/x", "origin/dev"]);
    expect(titles(data(), { ...ALL, text: "dev" })).toEqual({ branches: ["origin/dev"] });
    expect(titles(data(), { ...ALL, text: "  CACHE " })).toEqual({ pulls: ["#12 Fix the cache"] });
    expect(titles(data(), { ...ALL, chip: "pulls" })).toEqual({ pulls: ["#12 Fix the cache"] });
    expect(Object.keys(titles(data(), { chip: "conversations", text: "", showHidden: true }))).toEqual(["conversations", "hidden"]);
  });

  it("says under All how many branches it leaves out, and none while a filter or another chip shows them", () => {
    expect(chooseList(w, data(), ALL).branchesUnlisted).toBe(2);
    expect(chooseList(w, data(), { ...ALL, text: "dev" }).branchesUnlisted).toBe(0);
    expect(chooseList(w, data(), { ...ALL, chip: "branches" }).branchesUnlisted).toBe(0);
  });

  it("keeps under Branches a branch review started, and Compare two branches", () => {
    const d = data({ started: { ok: true, value: { reviews: [started({ kind: "branches", base: "main", head: "feature/x" })] } } });
    expect(titles(d, { ...ALL, chip: "branches" })).toEqual({ started: ["main ← feature/x"], branches: ["origin/dev"], else: ["Compare two branches…"] });
    // The compare row is a way, not a branch to review: not counted.
    expect(chooseList(w, d, ALL).counts.branches).toBe(2);
  });

  it("finds a row by the name of its group: 'uncommitted' keeps the Main checkout", () => {
    // The Main checkout's row says "not committed": only its group's name holds the word.
    expect(titles(data(), { ...ALL, text: "uncommitted" }).uncommitted).toEqual(["Main checkout", "Uncommitted changes · topic"]);
    expect(titles(data(), { ...ALL, text: "pull requests" })).toEqual({ pulls: ["#12 Fix the cache"] });
  });

  it("says once that neither the commits nor the files of a conversation were counted", () => {
    const row = { slug: "late", path: "C:/w/late", conversation: "c9", title: "Late", branch: "papote/late", base: { branch: "main", commit: "d".repeat(40) }, ahead: null, changed: null, gone: false };
    const trees = { ok: true, value: { state: "ok", worktrees: [row], total: 1 } } as unknown as ChooseData["trees"];
    const rows = chooseList(w, data({ trees }), ALL).groups.flatMap((g) => g.choices);
    expect(rows.find((c) => c.key === "conv:late")?.facts).toEqual(["not counted in time"]);
  });

  it("says each branch's commits the base has not, once counted, and nothing per row when they could not be", () => {
    const facts = (ahead: ChooseData["ahead"]): string[][] =>
      chooseList(w, data({ ahead }), { ...ALL, chip: "branches" }).groups.find((g) => g.group === "branches")!.choices.map((c) => c.facts);
    const counted = (base: string): ChooseData["ahead"] => ({ ok: true, value: { state: "ok", base, ahead: new Map([["feature/x", 1], ["origin/dev", 3]]) } });
    expect(facts(counted("main"))).toEqual([["1 commit"], ["3 commits"]]);
    // Not read yet, or read for another base: nothing said until it is read again.
    expect(facts(null)).toEqual([[], []]);
    expect(facts(counted("dev"))).toEqual([[], []]);
    // A branch the count missed (made since) says nothing; git that could not count (an older git, a timeout) is said once, above the rows (reviewChooser.ts).
    expect(facts({ ok: true, value: { state: "ok", base: "main", ahead: new Map() } })).toEqual([[], []]);
    expect(facts({ ok: true, value: { state: "failed", message: "update Git" } })).toEqual([[], []]);
    expect(facts({ ok: false, reason: "timed out" })).toEqual([[], []]);
  });

  it("counts the conversations, the pull requests and the branches for the chips, unknown while unread", () => {
    expect(chooseList(w, data(), ALL).counts).toEqual({ conversations: 2, pulls: 1, branches: 2 });
    expect(chooseList(w, data({ trees: null, pulls: null, branches: null }), ALL).counts).toEqual({ conversations: null, pulls: null, branches: null });
    // A failed read lists nothing of its own, and the rest stays.
    expect(titles(data({ trees: { ok: false, reason: "timed out" }, main: { ok: false, reason: "boom" }, started: { ok: false, reason: "x" } }))).toEqual({ pulls: ["#12 Fix the cache"], else: ["Compare two branches…"] });
  });
});

describe("the marks' keys and a review's counts", () => {
  it("writes a source's key as the backend does", () => {
    expect([
      keyOfSource({ kind: "pr", number: 3 }),
      keyOfSource({ kind: "pr", number: 3, base: "dev" }),
      keyOfSource({ kind: "folder", base: "main" }),
      keyOfSource({ kind: "folder", base: "main", folder: "w" }),
      keyOfSource({ kind: "branches", base: "main", head: "x" }),
      keyOfSource(CONV_SOURCE),
    ]).toEqual(["pr:3", "pr:3:dev", "folder::main", "folder:w:main", "branches:main...x", "branches:main...papote/fix-runner+uncommitted:fix-runner"]);
  });

  it("reads a review's counts and its first file edited since viewed", () => {
    expect(filledOf(review({ kind: "pr", number: 12 }) as unknown as ReviewOk)).toEqual({ total: 3, viewed: 1, edited: 1, editedPath: "src/b.rs" });
  });
});
