// The Review screen in the Git tab (views/reviewDiff.ts, reviewFile.ts, reviewHeader.ts): only the
// file, under its header and the line with ‹ File 1 of 3 ›, above the bar at the bottom; what it
// draws for an empty change, a renamed, deleted or binary file; stepping with ‹ ›; the Viewed switch;
// the end state once everything is viewed; and the failures (a review that cannot be read, a mark
// that is not kept). The list of files is the pane's (reviewRail.test.ts).

import { describe, expect, it } from "vitest";
import { FakeShell, preload } from "./fakeShell.ts";
import { PR_12, act, fileCalls, mainAction, marks, navText, rowOf, shown, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const button = (shell: FakeShell, label: string) => shell.one("ui-icon-button", { label });
const viewed = (shell: FakeShell) => shell.one("ui-switch", { label: "Viewed" });
const items = (shell: FakeShell): Record<string, unknown>[] => shell.one("ui-page-toolbar").props.items as Record<string, unknown>[];
const item = (shell: FakeShell, key: string): Record<string, unknown> | undefined => items(shell).find((i) => i.key === key);

describe("the Review screen's contents", () => {
  it("says there is nothing to review for an empty change", async () => {
    const { shell } = await startScreen([]);
    expect(texts(shell)).toContain("Nothing changed: there is nothing to review.");
    expect(shell.all("ui-tree")).toEqual([]);
    expect(shell.all("ui-diff")).toEqual([]);
  });

  it("shows the one file of a change, with no list, its place, its counts and the main action", async () => {
    const { shell, backend } = await startScreen([rowOf("src/only.ts", "unreviewed", { added: 4, removed: 2 })]);
    expect(shown(shell)).toBe("src/only.ts");
    expect(shell.one("ui-page-header").props).toMatchObject({ truncate: "middle", badge: { label: "M" } });
    expect(shell.all("ui-tree")).toEqual([]);
    // The diff fills the room, with no legend or change bar of its own: the line above says them.
    expect(shell.one("ui-diff").props).toMatchObject({ controls: false, fill: true, layout: "inline" });
    expect([button(shell, "Previous file").props.disabled, button(shell, "Next file").props.disabled]).toEqual([true, true]);
    expect(navText(shell)).toContain("File 1 of 1");
    expect(navText(shell)).toContain("− Merge base aaaaaaa · + feature/x");
    expect(texts(shell)).toEqual(expect.arrayContaining(["+1", "−0", "1 file left to view"]));
    expect(mainAction(shell)).toBe("Viewed, the last file");
    expect(shell.all("ui-button").filter((n) => shell.textOf(n) === "Skip")).toEqual([]);
    expect(fileCalls(backend)).toHaveLength(1);
  });

  it("opens the first file not viewed, and the file the address names when there is one", async () => {
    const files = [rowOf("a.ts", "reviewed"), rowOf("b.ts"), rowOf("c.ts")];
    expect(shown((await startScreen(files)).shell)).toBe("b.ts");
    expect(shown((await startScreen(files, { route: ["c.ts"] })).shell)).toBe("c.ts");
    // A file the review does not have is not swapped for another: the screen says so.
    const { shell } = await startScreen(files, { route: ["nope.ts"] });
    expect([shown(shell), shell.sent("navigate")]).toEqual([undefined, []]);
    expect(texts(shell)).toContain("nope.ts is not in this review.");
  });

  it("names a renamed file's old path, and turns Open in editor off for a deleted file", async () => {
    const renamed = await startScreen([rowOf("new.ts", "unreviewed", { letter: "R100", from: "old.ts" })]);
    expect(renamed.shell.one("ui-page-header").props).toMatchObject({ title: "new.ts", meta: "was old.ts", badge: { label: "R100" } });
    expect(fileCalls(renamed.backend)[0]).toMatchObject({ path: "new.ts", from: "old.ts" });
    expect(item(renamed.shell, "editor")).toMatchObject({ disabled: false, show: "menu" });
    const deleted = await startScreen([rowOf("gone.ts", "unreviewed", { letter: "D" })]);
    expect(deleted.shell.one("ui-page-header").props).toMatchObject({ badge: { label: "D", tone: "danger" } });
    expect(item(deleted.shell, "editor")).toMatchObject({ disabled: true });
  });

  it("says a binary file in place of its diff, with no change to step through", async () => {
    const { shell, backend } = await startScreen([rowOf("a.bin")]);
    backend.reviewFiles.set("a.bin", { ...(backend.reviewFiles.get("a.bin") as Record<string, unknown>), binary: true });
    await act(shell, shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    expect(shell.all("ui-diff")).toEqual([]);
    expect(shell.all("ui-icon-button", { label: "Next change" })).toEqual([]);
    expect(navText(shell)).toContain("File 1 of 1");
  });

  it("says why a review is refused instead of drawing a file", async () => {
    const { shell } = await startScreen([], { handlers: { "review.open": () => ({ state: "missing-ref", which: "head", message: "feature/x is not in this repository" }) } });
    expect(texts(shell)).toContain("A branch is not in this repository: fetch it first.");
    expect(shell.all("ui-diff")).toEqual([]);
  });

  it("asks to pick a source when the address names none", async () => {
    const { shell } = await startScreen([rowOf("a.ts")], { query: { view: "review" } });
    expect(shell.all("ui-empty", { title: "Pick what to review" })).toHaveLength(1);
  });

  it("says a review that cannot be read in a toast, and reads it again on Retry", async () => {
    let fail = true;
    const { shell, backend } = await startScreen([rowOf("a.ts")], { handlers: { "review.open": (args) => { if (fail) throw new Error("git exploded"); return structuredClone(backend.reviews.get(JSON.stringify(args.source))); } } });
    expect(shell.told("danger")).toEqual(["Could not read the review: git exploded"]);
    expect(shell.text()).toContain("Review not loaded");
    fail = false;
    shell.pressToast("git-review");
    await shell.settle();
    expect(shell.all("ui-diff")).toHaveLength(1);
  });
});

describe("one file at a time", () => {
  const files = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];

  it("steps to the next and the previous file with ‹ ›, off at the ends of the list", async () => {
    const { shell, backend } = await startScreen(files);
    expect(button(shell, "Previous file").props.disabled).toBe(true);
    await act(shell, button(shell, "Next file"), "press");
    expect(shown(shell)).toBe("b.ts");
    expect(navText(shell)).toContain("File 2 of 3");
    expect(button(shell, "Previous file").props.disabled).toBe(false);
    await act(shell, button(shell, "Next file"), "press");
    expect(button(shell, "Next file").props.disabled).toBe(true);
    await act(shell, button(shell, "Previous file"), "press");
    expect(shown(shell)).toBe("b.ts");
    expect(shell.all("ui-diff")).toHaveLength(1);
    expect(fileCalls(backend).map((c) => c.path)).toEqual(["a.ts", "b.ts", "c.ts", "b.ts"]);
  });

  it("follows the order the list was kept in until the pane tells its own", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "unreviewed", { added: 1 }), rowOf("b.ts", "unreviewed", { added: 9 })], { kept: { sort: "changes", list: "flat" } });
    expect(shown(shell)).toBe("b.ts");
    await act(shell, button(shell, "Next file"), "press");
    expect(shown(shell)).toBe("a.ts");
  });

  it("says a file's diff that could not be read in a toast, and Diff not loaded with Retry in its place", async () => {
    const { shell, backend } = await startScreen(files, { handlers: { "review.file": (args) => { if (args.path === "a.ts") throw new Error("no blob"); return backend.reviewFiles.get(String(args.path)); } } });
    expect(shell.told("danger")).toEqual(["Could not read the diff of a.ts: no blob"]);
    expect(shell.text()).toContain("Diff not loaded");
    // Nothing is drawn in red but the removed-lines count.
    expect(shell.all("ui-text", { tone: "danger" }).every((n) => shell.textOf(n).startsWith("−"))).toBe(true);
  });
});

describe("the Viewed switch", () => {
  it("marks the file through review.mark, updates the bar, and stays on the file", async () => {
    const { shell, backend } = await startScreen([rowOf("a.ts"), rowOf("b.ts")]);
    expect(mainAction(shell)).toBe("Viewed, next: b.ts");
    await act(shell, viewed(shell), "change", { checked: true });
    expect(marks(backend)).toEqual([{ handler: "review.mark", source: { kind: "branches", base: "main", head: "feature/x" }, path: "a.ts", reviewed: true, id: "id-a.ts" }]);
    expect(texts(shell)).toContain("1 file left to view");
    expect(shown(shell)).toBe("a.ts");
    expect(viewed(shell).props.checked).toBe(true);
    // A viewed file's main action only moves on.
    expect(mainAction(shell)).toBe("Next: b.ts");
  });

  it("takes the mark off again", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts")], { route: ["a.ts"] });
    expect(viewed(shell).props.checked).toBe(true);
    await act(shell, viewed(shell), "change", { checked: false });
    expect(texts(shell)).toContain("2 files left to view");
    expect(viewed(shell).props.checked).toBe(false);
  });

  it("counts an edited file as not viewed", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "modified"), rowOf("b.ts", "reviewed")]);
    expect(shown(shell)).toBe("a.ts");
    expect(viewed(shell).props.checked).toBe(false);
    expect(texts(shell)).toContain("1 file left to view");
  });

  it("keeps the switch as it was and tells a mark that the call could not keep", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts")], { handlers: { "review.mark": () => { throw new Error("boom"); } } });
    await act(shell, viewed(shell), "change", { checked: true });
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-review-mark", tone: "danger", text: "Could not mark a.ts: boom" });
    expect(texts(shell)).toContain("2 files left to view");
    expect(viewed(shell).props.checked).toBe(false);
  });

  it("tells a mark the backend refused, with its own sentence", async () => {
    const refused = { state: "refused", reason: "io", message: "the marks file is read-only" };
    const { shell } = await startScreen([rowOf("a.ts")], { handlers: { "review.mark": () => refused } });
    await act(shell, viewed(shell), "change", { checked: true });
    expect(shell.told("danger")).toEqual(["Could not mark a.ts: the marks file is read-only"]);
    expect(texts(shell)).toContain("1 file left to view");
  });

  it("does not mark a file that another source replaced while the call was out", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts")], { handlers: { "review.mark": async (args) => { await gate; return { state: "ok", key: "k", path: args.path, review: "reviewed", id: "x" }; } } });
    shell.holdCalls();
    shell.event(viewed(shell), "change", { checked: true });
    await shell.settle();
    shell.context([], { view: "review" });
    release();
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-empty", { title: "Pick what to review" })).toHaveLength(1);
  });
});

describe("all viewed", () => {
  it("shows the end message once the last file is marked, with no diff and no bar", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed", { added: 3, removed: 1 }), rowOf("b.ts", "unreviewed", { added: 2 })], { route: ["b.ts"] });
    expect(mainAction(shell)).toBe("Viewed, the last file");
    await act(shell, shell.one("ui-button", { tone: "primary" }), "press");
    const end = shell.one("ui-empty");
    expect(end.props.title).toBe("All 2 files viewed");
    expect(end.props.text).toBe("+5 −1 in all. Pick a file in the list to look at it again.");
    expect(shell.all("ui-diff")).toEqual([]);
    expect(shell.all("ui-switch", { label: "Viewed" })).toEqual([]);
    expect(mainAction(shell)).toBeNull();
    expect(shell.one("ui-page-header").props.title).toBe("Review");
  });

  it("leaves the end message when a file is marked not viewed again, from the pane", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts", "reviewed")]);
    expect(shell.one("ui-empty").props.title).toBe("All 2 files viewed");
    const moves = shell.sent("navigate").length;
    shell.viewEvent("review.marked", { state: "ok", key: "k", path: "a.ts", review: "unreviewed" });
    await shell.settle();
    // The end message gives way to the way to the file taken back; a mark heard from another view moves no address.
    expect(shell.all("ui-empty", { title: "All 2 files viewed" })).toEqual([]);
    expect(shell.sent("navigate")).toHaveLength(moves);
    expect(shown(shell)).toBeUndefined();
    await act(shell, shell.byText("ui-button", "Open the first file not viewed"), "press");
    expect(shown(shell)).toBe("a.ts");
  });

  it("says one file in the singular", async () => {
    const { shell } = await startScreen([rowOf("a.ts")]);
    await act(shell, viewed(shell), "change", { checked: true });
    expect(shell.one("ui-empty").props.title).toBe("All 1 file viewed");
  });

  it("opens on the end message when every file is already viewed", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts", "reviewed")]);
    expect(shell.one("ui-empty").props.title).toBe("All 2 files viewed");
    expect(shell.all("ui-diff")).toEqual([]);
  });

  it("links to the pull request when the source is one, and only to an https address", async () => {
    const pull = { number: 12, title: "Fix", author: "ana", head: "fix", base: "main", draft: false, url: "https://github.com/o/r/pull/12" };
    const query = { view: "review", kind: "pr", number: "12" };
    const { shell } = await startScreen([rowOf("a.ts", "reviewed")], { source: PR_12, query, more: { pull } });
    expect(shell.one("ui-link").props.href).toBe("https://github.com/o/r/pull/12");
    expect(shell.textOf(shell.one("ui-link"))).toBe("Open pull request #12 on GitHub");
    const bad = await startScreen([rowOf("a.ts", "reviewed")], { source: PR_12, query, more: { pull: { ...pull, url: "javascript:alert(1)" } } });
    expect(bad.shell.one("ui-empty")).toBeDefined();
    expect(bad.shell.all("ui-link")).toEqual([]);
  });
});
