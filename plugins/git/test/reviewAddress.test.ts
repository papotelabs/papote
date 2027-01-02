// The Review opened by an address (a card's See diff, See diff in a conversation's menu): the
// address the backend writes against what the views read and write (fixtures/reviewRoutes.json,
// read by the backend's tests too), the pane taking the pair the address names, the screen
// selecting the file it names and following the file shown, full hashes shortened, and a worktree
// that is gone or a change with no file said on the screen.

import { describe, expect, it, vi } from "vitest";
import routes from "./fixtures/reviewRoutes.json" with { type: "json" };
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { BRANCHES, PR_12, backend, compare, review } from "./reviewPaneFixtures.ts";
import { QUERY, act as actOn, fileCalls, paneOpens, range, rowOf, shown, startScreen, texts as screenTexts } from "./reviewScreenFixtures.ts";
import { readRoute } from "../views/changesCardModel.ts";
import { pathSegments, readTarget, reviewHref, reviewQuery, shortRef } from "../views/reviewModel.ts";
import { compareLabel, pairLine } from "../views/reviewPair.ts";
import { words } from "../views/strings.ts";

await preload(() => Promise.all([import("../views/review.ts"), import("../views/tab.ts")]));

const w = words("en");
const A = "a".repeat(40);
const B = "b".repeat(40);
const COMMIT = { kind: "branches", base: A, head: B };
const COMMIT_QUERY = { view: "review", kind: "branches", base: A, head: B };
const BRANCHES_QUERY = { view: "review", kind: "branches", base: "main", head: "feature/x" };
const GONE = { kind: "branches", base: "main", head: "papote/fix", uncommitted: true, folder: "fix" };
const GONE_QUERY = { view: "review", kind: "branches", base: "main", head: "papote/fix", uncommitted: "1", folder: "fix" };
const GONE_ANSWER = { state: "worktree-gone", message: "the worktree .papote/work/fix was removed, so this review has nothing left to read" };
const GONE_TEXT = "This worktree was removed: there is nothing left to compare.";
const NONE_TEXT = "Nothing changed: there is nothing to review.";

/** A `papote:` link's path and query. */
function parsed(href: string): { path: string[]; query: Record<string, string> } {
  const [path = "", search = ""] = href.replace(/^papote:/, "").split("?");
  return { path: path.split("/").map(decodeURIComponent), query: Object.fromEntries(new URLSearchParams(search)) };
}

describe("the Review screen's address", () => {
  it("is read and written by the views as the backend writes it", () => {
    expect(routes.length).toBeGreaterThanOrEqual(7);
    for (const c of routes) {
      const target = readTarget(c.route.query);
      expect(target, c.name).toEqual({ source: c.source, folder: null });
      if (target === null) continue;
      expect(reviewQuery(target), c.name).toEqual(c.route.query);
      expect(pathSegments(c.path), c.name).toEqual(c.route.path);
      expect(parsed(reviewHref(target, c.path)), c.name).toEqual({ path: [c.route.tab, ...c.route.path], query: { ...c.route.query, pane: `git:${c.route.pane}` } });
      expect(readRoute(c.route), c.name).toEqual({ target, path: c.path });
    }
  });

  it("shortens a full hash and nothing else", () => {
    expect([shortRef(A), shortRef("c".repeat(64)), shortRef("main"), shortRef("a".repeat(39)), shortRef("A".repeat(40)), shortRef("deadbeef"), shortRef("")]).toEqual(["aaaaaaa", "ccccccc", "main", "a".repeat(39), "A".repeat(40), "deadbeef", ""]);
    expect(pairLine(w, { kind: "branches", base: A, head: B })).toBe("aaaaaaa ← bbbbbbb");
    expect(pairLine(w, { kind: "folder", base: A, folder: "fix" })).toBe("aaaaaaa ← Uncommitted changes · fix");
    expect(pairLine(w, { kind: "folder", base: "main" })).toBe("main ← Uncommitted changes (main checkout)");
    expect(pairLine(w, { kind: "pr", number: 12 })).toBe("Pull request #12");
    expect([compareLabel(w, null), compareLabel(w, { kind: "pr", number: 3 }), compareLabel(w, { kind: "dirty" }), compareLabel(w, { kind: "dirty", folder: "fix" }), compareLabel(w, { kind: "branch", name: B, uncommitted: false })]).toEqual([
      "",
      "Pull request #3",
      "Uncommitted changes (main checkout)",
      "Uncommitted changes · fix",
      "bbbbbbb",
    ]);
  });
});

let shell: FakeShell;

/** The pane; with a `kept` source and no review in the address, Compare two branches… pressed, which reads it. */
async function startPane(b: FakeBackend, kept?: unknown, query: Record<string, string> = {}): Promise<void> {
  shell = new FakeShell(b.handlers());
  if (kept !== undefined) shell.state.set("review.source", kept);
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview([], query);
  await shell.settle();
  if (kept !== undefined && query.view === undefined) await compare(shell);
  expect(shell.refused).toEqual([]);
}

async function moved(path: string[], query: Record<string, string>): Promise<void> {
  shell.reviewContext(path, query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The pane shows the list of a review the address names: Review something else, then Compare two branches…, bring the pickers back over it. */
async function choose(): Promise<void> {
  shell.event(shell.byText("ui-button", "Review something else"), "press");
  await shell.settle();
  await compare(shell);
  expect(shell.refused).toEqual([]);
}

const picker = (label: "Base" | "Compare"): Node => shell.one("ui-picker", { label });
const chosen = (label: "Base" | "Compare"): string | undefined => (picker(label).props.options as { value: string; label: string }[]).find((o) => o.value === picker(label).props.value)?.label;
const texts = (): string[] => shell.all("ui-text").map((n) => shell.textOf(n));
const sources = (b: FakeBackend): unknown[] => b.reviewCalls.filter((c) => c.handler === "review.open").map((c) => c.source);

describe("the Review pane opened by an address", () => {
  it("takes the pair the address names over the kept one, and reads it once", async () => {
    const b = backend();
    await startPane(b, { source: PR_12, folder: null }, BRANCHES_QUERY);
    expect(sources(b)).toEqual([BRANCHES]);
    expect(shell.state.get("review.source")).toEqual({ source: BRANCHES, folder: null });
    expect(texts()).toEqual(expect.arrayContaining(["main ← feature/x", "1 of 3 files viewed"]));
    await choose();
    expect([picker("Base").props.value, picker("Compare").props.value]).toEqual(["br:main", "br:feature/x"]);
  });

  it("shows a commit the History opened without keeping it as the person's pick", async () => {
    const b = backend();
    await startPane(b, { source: PR_12, folder: null }, { ...BRANCHES_QUERY, from: "history" });
    expect(sources(b)).toEqual([BRANCHES]);
    expect(shell.state.get("review.source")).toEqual({ source: PR_12, folder: null });
    await moved([], { ...COMMIT_QUERY, from: "history" });
    expect(sources(b).at(-1)).toEqual(COMMIT);
    expect(shell.state.get("review.source")).toEqual({ source: PR_12, folder: null });
  });

  it("takes a pair an address names later, and reads nothing for the same address again", async () => {
    const b = backend();
    await startPane(b, { source: PR_12, folder: null });
    expect(sources(b)).toEqual([PR_12]);
    await moved([], BRANCHES_QUERY);
    expect(sources(b)).toEqual([PR_12, BRANCHES]);
    await choose();
    expect(picker("Compare").props.value).toBe("br:feature/x");
    expect(shell.state.get("review.source")).toEqual({ source: BRANCHES, folder: null });
    // The same link again, and the screen following a file: the pair is the pane's already.
    await moved([], BRANCHES_QUERY);
    await moved(["src", "a.rs"], BRANCHES_QUERY);
    expect(sources(b)).toEqual([PR_12, BRANCHES]);
    // An address of another page names no pair: the pane keeps its own.
    await moved([], {});
    expect(picker("Compare").props.value).toBe("br:feature/x");
  });

  it("does not read its own pick a second time when its address comes back", async () => {
    const b = backend();
    await startPane(b, { source: BRANCHES, folder: null });
    const before = shell.sent("navigate").length;
    shell.event(picker("Compare"), "change", { value: "dirty:" });
    await shell.settle();
    const folder = { kind: "folder", base: "main" };
    expect(sources(b)).toEqual([BRANCHES, folder]);
    expect(shell.sent("navigate")).toHaveLength(before + 1);
    await moved([], { view: "review", kind: "folder", base: "main" });
    await moved(["src", "a.rs"], { view: "review", kind: "folder", base: "main" });
    expect(sources(b)).toEqual([BRANCHES, folder]);
    // The pick opened the review: the pane is its list now.
    await choose();
    expect(picker("Compare").props.value).toBe("dirty:");
  });

  it("shows a commit pair by its short hashes", async () => {
    const b = backend();
    b.reviews.set(JSON.stringify(COMMIT), review(COMMIT));
    await startPane(b, undefined, COMMIT_QUERY);
    expect(sources(b)).toEqual([COMMIT]);
    expect(texts()).toContain("aaaaaaa ← bbbbbbb");
    await choose();
    expect([chosen("Base"), chosen("Compare")]).toEqual(["aaaaaaa", "bbbbbbb"]);
    const drawn = JSON.stringify(shell.all("ui-picker").map((p) => (p.props.options as { label: string }[]).map((o) => o.label)));
    expect(drawn.includes(A) || drawn.includes(B)).toBe(false);
  });

  it("says a worktree that is gone, and a change with no file", async () => {
    const b = backend();
    b.reviews.set(JSON.stringify(GONE), GONE_ANSWER);
    await startPane(b, undefined, GONE_QUERY);
    expect(texts()).toEqual(expect.arrayContaining([GONE_TEXT, GONE_ANSWER.message]));
    // The side the lists lack is named by its branch, not by the picker's own value.
    expect(chosen("Compare")).toBe("papote/fix");
    expect(shell.toasts()).toEqual([]);
    b.reviews.set(JSON.stringify(BRANCHES), review(BRANCHES, { files: [], counts: { unreviewed: 0, reviewed: 0, modified: 0 }, total: 0 }));
    await moved([], BRANCHES_QUERY);
    expect(texts()).toContain(NONE_TEXT);
    expect([shell.all("ui-tree"), shell.all("ui-progress")]).toEqual([[], []]);
  });
});

const FLAT = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];
/** The person opens `path` in the pane's list, which writes the window's address. */
const pick = (s: FakeShell, path: string): Promise<void> => paneOpens(s, path);
const opens = (b: FakeBackend): number => b.reviewCalls.filter((c) => c.handler === "review.open").length;
/** The file each `review.open` asked the list to hold. */
const asked = (b: FakeBackend): unknown[] => b.reviewCalls.filter((c) => c.handler === "review.open").map((c) => c.path);
const written = (s: FakeShell): unknown => s.sent("navigate").at(-1);

/** The tab's address moved to `path` of the same review. */
async function at(s: FakeShell, path: string[], query: Record<string, string> = QUERY): Promise<void> {
  s.context(path, query);
  await s.settle();
  expect(s.refused).toEqual([]);
  await range(s);
}

describe("the Review screen opened by an address", () => {
  it("writes the file it shows into the address, and reads nothing when that address comes back", async () => {
    const { shell: s, backend: b } = await startScreen(FLAT);
    // The address named no file: the first one not viewed is shown, and the address takes it.
    expect(shown(s)).toBe("a.ts");
    expect(written(s)).toMatchObject({ path: ["a.ts"], query: QUERY, replace: true });
    const read = [opens(b), fileCalls(b).length];
    await at(s, ["a.ts"]);
    expect([opens(b), fileCalls(b).length]).toEqual(read);
    // The pane opens b.ts by writing the address: the screen shows it, writes nothing and reads no review.
    await pick(s, "b.ts");
    expect(s.sent("navigate")).toHaveLength(1);
    expect([opens(b), fileCalls(b).map((c) => c.path)]).toEqual([read[0], ["a.ts", "b.ts"]]);
    expect(shown(s)).toBe("b.ts");
  });

  it("selects the file a link names, on another file of the review and for the same link again", async () => {
    const { shell: s } = await startScreen(FLAT, { route: ["c.ts"] });
    expect(shown(s)).toBe("c.ts");
    // The address already names the file shown: nothing is written.
    expect(s.sent("navigate")).toEqual([]);
    // The person moves to another file; the same link is then another address, and selects its file again.
    await pick(s, "b.ts");
    await at(s, ["b.ts"]);
    await at(s, ["c.ts"]);
    expect(shown(s)).toBe("c.ts");
    // A link to another file while the review is open on one.
    await at(s, ["a.ts"]);
    expect(shown(s)).toBe("a.ts");
    // A link to the review's list keeps the file shown, and the address follows.
    await at(s, []);
    expect([shown(s), written(s)]).toEqual(["a.ts", expect.objectContaining({ path: ["a.ts"], replace: true })]);
  });

  it("says a file the review lacks instead of opening another, until the person picks one", async () => {
    const { shell: s, backend: b } = await startScreen(FLAT, { route: ["b.ts"] });
    const said = (): unknown[] => [shown(s), screenTexts(s).includes("ghost.ts is not in this review."), s.sent("navigate")];
    // A card named a file committed or reverted since: no other file opens in its place, and the address stays the card's.
    await at(s, ["ghost.ts"]);
    expect(said()).toEqual([undefined, true, []]);
    expect(fileCalls(b).map((c) => c.path)).toEqual(["b.ts"]);
    // Reading again (Refresh, a notice) keeps saying it, and asks for that file in case it is back.
    await actOn(s, s.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect(said()).toEqual([undefined, true, []]);
    expect(asked(b)).toEqual(["b.ts", "ghost.ts", "ghost.ts"]);
    // The pane's list is there to pick from.
    await pick(s, "c.ts");
    expect([shown(s), s.sent("navigate")]).toEqual(["c.ts", []]);
  });

  it("asks the review for the file it opens on, which a list cut at its limit then still holds", async () => {
    const { shell: s, backend: b } = await startScreen(FLAT, { route: ["c.ts"] });
    expect(asked(b)).toEqual(["c.ts"]);
    // Refresh asks for the file shown, and stays on it.
    await pick(s, "b.ts");
    await actOn(s, s.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect([asked(b), shown(s)]).toEqual([["c.ts", "b.ts"], "b.ts"]);
    // An address that names no file asks for none.
    expect(asked((await startScreen(FLAT)).backend)).toEqual([undefined]);
  });

  it("reads another review an address names, on its file", async () => {
    // The address names c.ts already: the other review's link names the same path, and it is that file which opens, not the review's first.
    const { shell: s, backend: b } = await startScreen(FLAT, { route: ["c.ts"] });
    b.reviews.set(JSON.stringify(COMMIT), { ...review(COMMIT), files: [rowOf("a.ts"), rowOf("c.ts")], counts: { unreviewed: 2, reviewed: 0, modified: 0 }, total: 2 });
    await at(s, ["c.ts"], COMMIT_QUERY);
    expect(shown(s)).toBe("c.ts");
    // The head side is shown by its short hash.
    expect((s.one("ui-diff").props.b as { label: string }).label).toBe("bbbbbbb");
    expect(s.text().includes(A)).toBe(false);
  });

  it("says a worktree that is gone and a change with no file, in place of the files", async () => {
    const gone = await startScreen(FLAT, { source: GONE, query: GONE_QUERY, handlers: { "review.open": () => GONE_ANSWER } });
    expect(screenTexts(gone.shell)).toEqual(expect.arrayContaining([GONE_TEXT, GONE_ANSWER.message]));
    expect(gone.shell.all("ui-diff")).toEqual([]);
    expect(gone.shell.toasts()).toEqual([]);
    expect(gone.shell.sent("navigate")).toEqual([]);
    const none = await startScreen([]);
    expect(screenTexts(none.shell)).toContain(NONE_TEXT);
    expect(none.shell.sent("navigate")).toEqual([]);
  });
});
