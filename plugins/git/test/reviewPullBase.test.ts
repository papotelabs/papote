// A pull request reviewed against a base the person chose (the Base picker, with a pull request on
// the Compare side): the source stays the pull request, `{ kind: "pr", number, base }`, so the
// backend still reads the commit it fetched for it, never a branch of its head's name. What the
// pane sends, the address and the kept choice, the pickers and the screen's words.

import { describe, expect, it, vi } from "vitest";
import type { BranchesOk } from "../shared/branches.ts";
import type { Pull, ReviewSource } from "../shared/review.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { readKept, readTarget, reviewHref, reviewQuery } from "../views/reviewModel.ts";
import { applyPick, pairLine, pairOf, pullBase, sourceOf, valueOn, type Lists, type Pair } from "../views/reviewPair.ts";
import { words } from "../views/strings.ts";
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { PR_12, backend, compare, review } from "./reviewPaneFixtures.ts";
import { rowOf, startRail, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => Promise.all([import("../views/review.ts"), import("../views/tab.ts")]));

const w = words("en");
const ON_DEV = { kind: "pr", number: 12, base: "origin/dev" } as const;
const PULL: Pull = { number: 12, title: "Fix the cache", author: "ana", head: "fix", base: "main", draft: false, url: "https://github.com/o/r/pull/12" };
const BRANCHES = { state: "ok", branch: "main", head: "a", local: [{ name: "main" }, { name: "dev" }], remote: [{ ref: "origin/dev" }] } as unknown as BranchesOk;
const lists = (pulls: Pull[] = [PULL], trees: WorktreesOk | null = null): Lists => ({ trees, branches: BRANCHES, pulls });
const pr12: Pair = { base: "", compare: { kind: "pr", number: 12 } };

function pick(pair: Pair, side: "base" | "compare", value: string, l: Lists = lists()): Pair {
  const picked = applyPick(pair, side, value, l);
  expect(picked).not.toBeNull();
  return picked!.pair;
}

describe("the Base picked for a pull request", () => {
  it("keeps the pull request and names the base chosen", () => {
    const pair = pick(pr12, "base", "br:origin/dev");
    expect(pair).toEqual({ base: "origin/dev", compare: { kind: "pr", number: 12, base: "origin/dev" } });
    expect(sourceOf(pair)).toEqual(ON_DEV);
    expect(pullBase(pair, [PULL])).toBe("origin/dev");
    expect(valueOn(pair, "base", lists())).toBe("br:origin/dev");
  });

  it("keeps it too when the pull requests are not listed", () => {
    expect(sourceOf(pick(pr12, "base", "br:origin/dev", lists([])))).toEqual(ON_DEV);
  });

  it("goes back to the pull request's own base when that one is picked", () => {
    const pair = pick(pick(pr12, "base", "br:origin/dev"), "base", "br:main");
    expect(sourceOf(pair)).toEqual(PR_12);
    expect(pullBase(pair, [PULL])).toBe("main");
  });

  it("is kept by a branch picked on Compare, and left by another pull request", () => {
    const chosen = pick(pr12, "base", "br:origin/dev");
    expect(sourceOf(pick(chosen, "compare", "br:feature/x"))).toEqual({ kind: "branches", base: "origin/dev", head: "feature/x" });
    expect(sourceOf(pick(chosen, "compare", "pr:13"))).toEqual({ kind: "pr", number: 13 });
  });

  it("is selected by the value its picker lists it under, a worktree's too", () => {
    const trees = { state: "ok", main: { branch: "main", head: "a" }, worktrees: [{ slug: "w", path: "C:/w", conversation: null, title: null, branch: "dev", ahead: null, changed: null }] } as unknown as WorktreesOk;
    const pair = pick(pr12, "base", "wt:dev", lists([PULL], trees));
    expect(sourceOf(pair)).toEqual({ kind: "pr", number: 12, base: "dev" });
    expect(valueOn(pair, "base", lists([PULL], trees))).toBe("wt:dev");
    expect(valueOn(pr12, "base", lists([PULL], trees))).toBe("br:main");
  });

  it("goes into the address and the kept choice, and comes back from them", () => {
    const target = { source: ON_DEV as ReviewSource, folder: null };
    expect(reviewQuery(target)).toEqual({ view: "review", kind: "pr", number: "12", base: "origin/dev" });
    const query = Object.fromEntries(new URLSearchParams(reviewHref(target, "src/a.rs").split("?")[1]));
    expect(readTarget(query)).toEqual(target);
    expect(readKept(target)).toEqual(target);
    expect(sourceOf(pairOf(ON_DEV))).toEqual(ON_DEV);
    // An address without it is the pull request on its own base, as before; one with a base that is no ref names no review.
    expect(readTarget({ view: "review", kind: "pr", number: "12" })).toEqual({ source: PR_12, folder: null });
    for (const base of ["", "-x", "a b"]) expect(readTarget({ view: "review", kind: "pr", number: "12", base })).toBeNull();
    expect(readKept({ source: { kind: "pr", number: 12, base: 3 }, folder: null })).toBeNull();
  });

  it("is said in the pair's line, with the pull request's branch once the review is read", () => {
    expect(pairLine(w, ON_DEV)).toBe("origin/dev ← Pull request #12");
    expect(pairLine(w, ON_DEV, { ok: true, value: { ...(review(ON_DEV) as object), pull: PULL } as never })).toBe("origin/dev ← Pull request #12 (fix)");
    expect(pairLine(w, PR_12 as ReviewSource, { ok: true, value: { ...(review(PR_12) as object), pull: PULL } as never })).toBe("Pull request #12");
  });
});

let shell: FakeShell;

/** The pane with no review in its address, Compare two branches… pressed: the picker, the kept source read. */
async function startPane(b: FakeBackend, kept?: unknown): Promise<void> {
  shell = new FakeShell(b.handlers());
  if (kept !== undefined) shell.state.set("review.source", kept);
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview();
  await shell.settle();
  await compare(shell);
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const picker = (label: "Base" | "Compare"): Node => shell.one("ui-picker", { label });
const lastOpen = (b: FakeBackend): unknown => b.reviewCalls.filter((c) => c.handler === "review.open").at(-1)?.source;

describe("the Review pane on a pull request whose Base is changed", () => {
  for (const listed of [true, false]) {
    it(`sends the pull request with the base chosen, and keeps it${listed ? "" : ", the pull requests not listed"}`, async () => {
      const b = backend();
      if (!listed) b.pulls = { state: "refused", reason: "not-github", message: "origin is not a GitHub remote" };
      b.reviews.set(JSON.stringify(ON_DEV), review(ON_DEV));
      await startPane(b, { source: PR_12, folder: null });
      await act(picker("Base"), "change", { value: "br:origin/dev" });
      expect(lastOpen(b)).toEqual(ON_DEV);
      // The review opened: the pane is its list. Review something else, then Compare two branches…, bring the pickers back.
      await act(shell.byText("ui-button", "Review something else"), "press");
      await compare(shell);
      expect(picker("Base").props.value).toBe("br:origin/dev");
      expect(picker("Compare").props.value).toBe("pr:12");
      expect(shell.state.get("review.source")).toEqual({ source: ON_DEV, folder: null });
      expect(String(shell.sent("navigate").at(-1)?.route)).toContain("kind=pr&number=12&base=origin%2Fdev");
    });
  }

  it("reads the kept choice back with its base", async () => {
    const b = backend();
    b.reviews.set(JSON.stringify(ON_DEV), review(ON_DEV));
    await startPane(b, { source: ON_DEV, folder: null });
    expect(lastOpen(b)).toEqual(ON_DEV);
    expect([picker("Base").props.value, picker("Compare").props.value]).toEqual(["br:origin/dev", "pr:12"]);
  });
});

describe("a pull request's review open on a base chosen", () => {
  const opened = { source: ON_DEV, query: { view: "review", kind: "pr", number: "12", base: "origin/dev" }, more: { pull: PULL, base: { ref: "origin/dev" }, head: { ref: "fix" } } };

  it("is named in the pane by its title over the base chosen, never the pull request's own", async () => {
    const { shell: s } = await startRail([rowOf("a.ts")], opened);
    expect(texts(s)).toContain("origin/dev ← Pull request #12 (fix)");
    expect(texts(s)).not.toContain("main ← fix");
  });

  it("labels the diff's sides with the merge base and the pull request", async () => {
    const { shell: s, backend: b } = await startScreen([rowOf("a.ts")], opened);
    expect(b.reviewCalls.filter((c) => c.handler === "review.open").map((c) => c.source)).toEqual([ON_DEV]);
    const diff = s.one("ui-diff").props as { a: { label: string }; b: { label: string } };
    expect([diff.a.label, diff.b.label]).toEqual(["Merge base aaaaaaa", "Pull request #12"]);
  });
});
