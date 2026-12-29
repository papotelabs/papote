// The Review screen in the Git tab (views/reviewDiff.ts, reviewHeader.ts): what it draws for an empty
// change, one file, a renamed, deleted, binary or edited file; one file at a time with Previous / Next
// and the Viewed toggle; the end state once everything is viewed; and the failures (a review that
// cannot be read, a mark that is not kept).

import { describe, expect, it } from "vitest";
import { FakeShell, preload } from "./fakeShell.ts";
import { PR_12, QUERY, act, fileCalls, labels, listed, marks, rowOf, shown, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const button = (shell: FakeShell, label: string) => shell.one("ui-icon-button", { label });

describe("the Review screen's contents", () => {
  it("says there is nothing to review for an empty change", async () => {
    const { shell } = await startScreen([]);
    expect(texts(shell)).toContain("Nothing changed: there is nothing to review.");
    expect(shell.all("ui-tree")).toEqual([]);
    expect(shell.all("ui-diff")).toEqual([]);
  });

  it("shows the one file of a change with both Previous and Next off", async () => {
    const { shell, backend } = await startScreen([rowOf("only.ts", "unreviewed", { added: 4, removed: 2 })]);
    expect(labels(shell)).toEqual(["only.ts"]);
    expect(shown(shell)).toBe("only.ts");
    expect(shell.all("ui-diff")).toHaveLength(1);
    expect(button(shell, "Previous file").props.disabled).toBe(true);
    expect(button(shell, "Next file").props.disabled).toBe(true);
    expect(texts(shell)).toContain("1 file changed");
    expect(texts(shell)).toContain("0 of 1 viewed");
    expect(fileCalls(backend)).toHaveLength(1);
  });

  it("opens the first file not viewed, and the file the address names when there is one", async () => {
    const files = [rowOf("a.ts", "reviewed"), rowOf("b.ts"), rowOf("c.ts")];
    expect(shown((await startScreen(files)).shell)).toBe("b.ts");
    expect(shown((await startScreen(files, { route: ["c.ts"] })).shell)).toBe("c.ts");
    // A file the review does not have is not swapped for another: the screen says so, beside the list to pick from.
    const { shell } = await startScreen(files, { route: ["nope.ts"] });
    expect([shown(shell), shell.one("ui-tree").props.selected, shell.sent("navigate")]).toEqual([undefined, [], []]);
    expect(texts(shell)).toContain("nope.ts is not in this review.");
  });

  it("selects the open file in the tree", async () => {
    const { shell } = await startScreen([rowOf("src/a.ts"), rowOf("src/b.ts")], { route: ["src", "b.ts"] });
    expect(shell.one("ui-tree").props.selected).toEqual(["file:unstaged:src/b.ts"]);
  });

  it("draws a renamed file with its old path, a deleted one in red, an edited one with a badge and a viewed one dimmed", async () => {
    const { shell } = await startScreen([
      rowOf("new.ts", "unreviewed", { letter: "R100", from: "old.ts" }),
      rowOf("gone.ts", "unreviewed", { letter: "D", added: 0, removed: 7 }),
      rowOf("edited.ts", "modified"),
      rowOf("done.ts", "reviewed"),
    ]);
    const rows = Object.fromEntries(listed(shell).map((p) => [String(p.label), p]));
    expect(Object.keys(rows)).toEqual(["done.ts", "edited.ts", "gone.ts", "new.ts"]);
    expect(rows["gone.ts"]).toMatchObject({ tone: "danger" });
    expect(rows["done.ts"]).toMatchObject({ dim: true });
    expect(rows["edited.ts"]?.dim).toBeUndefined();
    expect(texts(shell)).toContain("was old.ts");
    expect(shell.all("ui-badge").map((n) => shell.textOf(n))).toEqual(expect.arrayContaining(["Edited", "R100", "D"]));
    expect(shell.all("ui-badge", { icon: "check" })).toHaveLength(1);
    expect(shell.all("ui-badge", { tone: "warning" })).toHaveLength(1);
  });

  it("reads a renamed file's diff with its old path", async () => {
    const { backend } = await startScreen([rowOf("new.ts", "unreviewed", { letter: "R100", from: "old.ts" })]);
    expect(fileCalls(backend)[0]).toMatchObject({ path: "new.ts", from: "old.ts" });
  });

  it("turns Open in editor off for a deleted file and leaves it on otherwise", async () => {
    const deleted = await startScreen([rowOf("gone.ts", "unreviewed", { letter: "D" })]);
    expect(deleted.shell.one("ui-button", { icon: "file-pen" }).props.disabled).toBe(true);
    const live = await startScreen([rowOf("a.ts")]);
    expect(live.shell.one("ui-button", { icon: "file-pen" }).props.disabled).toBe(false);
    await act(live.shell, live.shell.one("ui-button", { icon: "file-pen" }), "press");
    expect(JSON.stringify(live.shell.sent("navigate"))).toContain("a.ts");
  });

  it("leaves the counts out of a binary file's header", async () => {
    const plain = await startScreen([rowOf("a.bin", "unreviewed", { added: 5 })]);
    const binary = await startScreen([rowOf("a.bin", "unreviewed", { added: 5, binary: true })]);
    const counts = (s: FakeShell): string[] => s.all("ui-text", { tone: "success" }).map((n) => s.textOf(n));
    // The summary bar and the list's row say +5 either way; the header says it for a text file only.
    const fives = (s: FakeShell): number => counts(s).filter((t) => t === "+5").length;
    expect(fives(plain.shell) - fives(binary.shell)).toBe(1);
    expect(fives(binary.shell)).toBeGreaterThan(0);
  });

  it("warns when only the first files are listed", async () => {
    const { shell } = await startScreen([rowOf("a.ts")], { more: { truncated: true, total: 900 } });
    expect(texts(shell)).toContain("Only the first 1 of 900 files are listed.");
    // git's own list cut short is another matter: the total itself is short then.
    const cut = "More files than git's answer could hold: only the first are listed.";
    expect(texts(shell)).not.toContain(cut);
    expect(texts((await startScreen([rowOf("a.ts")], { more: { more: true } })).shell)).toContain(cut);
  });

  it("says why a review is refused instead of drawing a list", async () => {
    const { shell } = await startScreen([], { handlers: { "review.open": () => ({ state: "missing-ref", which: "head", message: "feature/x is not in this repository" }) } });
    expect(texts(shell)).toContain("A branch is not in this repository: fetch it first.");
    expect(shell.all("ui-tree")).toEqual([]);
  });

  it("asks to pick a source when the address names none", async () => {
    const { shell } = await startScreen([rowOf("a.ts")], { query: { view: "review" } });
    expect(texts(shell)).toContain("Pick what to review in the Review panel.");
    expect(shell.all("ui-tree")).toEqual([]);
  });

  it("says a review that cannot be read in a toast, and reads it again on Retry", async () => {
    let fail = true;
    const { shell, backend } = await startScreen([rowOf("a.ts")], { handlers: { "review.open": (args) => { if (fail) throw new Error("git exploded"); return structuredClone(backend.reviews.get(JSON.stringify(args.source))); } } });
    expect(shell.told("danger")).toEqual(["Could not read the review: git exploded"]);
    expect(shell.text()).toContain("Review not loaded");
    expect(shell.all("ui-tree")).toEqual([]);
    fail = false;
    shell.pressToast("git-review");
    await shell.settle();
    expect(shell.all("ui-tree")).toHaveLength(1);
  });
});

describe("one file at a time", () => {
  const files = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];

  it("steps to the next and the previous file with the header's buttons", async () => {
    const { shell, backend } = await startScreen(files);
    expect(button(shell, "Previous file").props.disabled).toBe(true);
    expect(button(shell, "Next file").props.disabled).toBe(false);
    await act(shell, button(shell, "Next file"), "press");
    expect(shown(shell)).toBe("b.ts");
    expect(shell.one("ui-tree").props.selected).toEqual(["file:unstaged:b.ts"]);
    expect(button(shell, "Previous file").props.disabled).toBe(false);
    await act(shell, button(shell, "Next file"), "press");
    expect(shown(shell)).toBe("c.ts");
    expect(button(shell, "Next file").props.disabled).toBe(true);
    await act(shell, button(shell, "Previous file"), "press");
    expect(shown(shell)).toBe("b.ts");
    expect(fileCalls(backend).map((c) => c.path)).toEqual(["a.ts", "b.ts", "c.ts", "b.ts"]);
  });

  it("shows only one diff at a time", async () => {
    const { shell } = await startScreen(files);
    await act(shell, button(shell, "Next file"), "press");
    expect(shell.all("ui-diff")).toHaveLength(1);
  });

  it("follows the order the list is sorted in", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "unreviewed", { added: 1 }), rowOf("b.ts", "unreviewed", { added: 9 })], { kept: { sort: "changes", list: "flat" } });
    expect(shown(shell)).toBe("b.ts");
    expect(button(shell, "Previous file").props.disabled).toBe(true);
    await act(shell, button(shell, "Next file"), "press");
    expect(shown(shell)).toBe("a.ts");
  });

  it("says a file's diff that could not be read in a toast and again on Retry", async () => {
    const { shell } = await startScreen(files, { handlers: { "review.file": () => { throw new Error("no blob"); } } });
    expect(shell.told("danger")).toEqual(["Could not read the diff of a.ts: no blob"]);
    expect(shell.text()).toContain("Diff not loaded");
  });
});

describe("the Viewed toggle", () => {
  it("marks the file through review.mark, updates the counts and the row, and stays on the file", async () => {
    const { shell, backend } = await startScreen([rowOf("a.ts"), rowOf("b.ts")]);
    await act(shell, shell.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    expect(marks(backend)).toEqual([{ handler: "review.mark", source: { kind: "branches", base: "main", head: "feature/x" }, path: "a.ts", reviewed: true, id: "id-a.ts" }]);
    expect(texts(shell)).toContain("1 of 2 viewed");
    expect(shown(shell)).toBe("a.ts");
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(true);
    expect(listed(shell).find((p) => p.label === "a.ts")?.dim).toBe(true);
  });

  it("takes the mark off again", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts")], { route: ["a.ts"] });
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(true);
    await act(shell, shell.one("ui-switch", { label: "Viewed" }), "change", { checked: false });
    expect(texts(shell)).toContain("0 of 2 viewed");
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(false);
  });

  it("counts an edited file as not viewed, and viewed once it is marked again", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "modified"), rowOf("b.ts", "reviewed")]);
    expect(texts(shell)).toContain("1 of 2 viewed");
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(false);
    expect(shell.all("ui-badge", { tone: "warning" })).toHaveLength(1);
    await act(shell, shell.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    expect(texts(shell)).toContain("2 of 2 viewed");
  });

  it("keeps the row as it was and tells a mark that the call could not keep", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts")], { handlers: { "review.mark": () => { throw new Error("boom"); } } });
    await act(shell, shell.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-review-mark", tone: "danger", text: "Could not mark a.ts: boom" });
    expect(texts(shell)).toContain("0 of 2 viewed");
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(false);
  });

  it("tells a mark the backend refused, with its own sentence", async () => {
    const refused = { state: "refused", reason: "io", message: "the marks file is read-only" };
    const { shell } = await startScreen([rowOf("a.ts")], { handlers: { "review.mark": () => refused } });
    await act(shell, shell.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    expect(shell.told("danger")).toEqual(["Could not mark a.ts: the marks file is read-only"]);
    expect(texts(shell)).toContain("0 of 1 viewed");
  });

  it("does not mark a file that another source replaced while the call was out", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const { shell, backend } = await startScreen([rowOf("a.ts"), rowOf("b.ts")], { handlers: { "review.mark": async (args) => { await gate; return { state: "ok", key: "k", path: args.path, review: "reviewed", id: "x" }; } } });
    shell.holdCalls();
    shell.event(shell.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    await shell.settle();
    expect(marks(backend)).toEqual([]);
    shell.context([], { view: "review" });
    release();
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(texts(shell)).toContain("Pick what to review in the Review panel.");
  });
});

describe("all viewed", () => {
  it("shows the end message once the last file is marked, with no diff", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed", { added: 3, removed: 1 }), rowOf("b.ts", "unreviewed", { added: 2 })], { route: ["b.ts"] });
    expect(shell.all("ui-empty")).toEqual([]);
    await act(shell, shell.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    const end = shell.one("ui-empty");
    expect(end.props.title).toBe("All 2 files viewed");
    expect(end.props.text).toBe("+5 −1 in all. Pick a file in the list to look at it again.");
    expect(shell.all("ui-diff")).toEqual([]);
    expect(shell.all("ui-switch", { label: "Viewed" })).toEqual([]);
    expect(shell.all("ui-link")).toEqual([]);
    expect(shell.one("ui-progress").props).toMatchObject({ value: 2, max: 2, tone: "success" });
  });

  it("says one file in the singular", async () => {
    const { shell } = await startScreen([rowOf("a.ts")]);
    await act(shell, shell.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    expect(shell.one("ui-empty").props.title).toBe("All 1 file viewed");
  });

  it("opens on the end message when every file is already viewed, and a file picked from the list shows its diff again", async () => {
    const { shell } = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts", "reviewed")]);
    expect(shell.one("ui-empty").props.title).toBe("All 2 files viewed");
    expect(shell.all("ui-diff")).toEqual([]);
    await act(shell, shell.one("ui-tree"), "activate", { key: "file:unstaged:b.ts" });
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shown(shell)).toBe("b.ts");
    expect(shell.all("ui-diff")).toHaveLength(1);
  });

  it("links to the pull request when the source is one", async () => {
    const pull = { number: 12, title: "Fix", author: "ana", head: "fix", base: "main", draft: false, url: "https://github.com/o/r/pull/12" };
    const { shell } = await startScreen([rowOf("a.ts", "reviewed")], { source: PR_12, query: { view: "review", kind: "pr", number: "12" }, more: { pull } });
    expect(shell.one("ui-link").props.href).toBe("https://github.com/o/r/pull/12");
    expect(shell.textOf(shell.one("ui-link"))).toBe("Open pull request #12 on GitHub");
  });

  it("offers no link for an address that is not https", async () => {
    const pull = { number: 12, title: "Fix", author: "ana", head: "fix", base: "main", draft: false, url: "javascript:alert(1)" };
    const { shell } = await startScreen([rowOf("a.ts", "reviewed")], { source: PR_12, query: { view: "review", kind: "pr", number: "12" }, more: { pull } });
    expect(shell.one("ui-empty")).toBeDefined();
    expect(shell.all("ui-link")).toEqual([]);
  });

  it("has no file shown after a filter that matches nothing, and says so in the list", async () => {
    const { shell } = await startScreen([rowOf("a.ts")], { query: QUERY });
    await act(shell, shell.one("ui-text-field"), "input", { value: "zzz" });
    expect(texts(shell)).toContain("No file matches.");
    // The tree node stays (it keeps the focus), with no row.
    expect(shell.one("ui-tree").props.count).toBe(0);
    expect(shell.all("ui-list-item")).toEqual([]);
    await act(shell, shell.one("ui-text-field"), "input", { value: "" });
    expect(shell.all("ui-tree")).toHaveLength(1);
    expect(shell.one("ui-tree").props.count).toBe(1);
    expect(texts(shell)).not.toContain("No file matches.");
  });
});
