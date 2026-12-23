// The two selectors of the top bar (views/branch.ts) against a stand-in shell: the folder selector
// (folderView.ts), a chip of its own beside the branch chip whose dropdown lists the main checkout
// and the conversations' worktrees, and the branch selector while a worktree is looked at: locked,
// with a lock on its chip, the reason at the top of its dropdown and its rows drawn disabled. Which
// folder and which branch are two controls: a row of one never does the other's work.

import { afterEach, describe, expect, it, vi } from "vitest";
import { preload, type FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { branchChip, branchPopover, chipsRow, folderBox, folderChip, folderChips, folderPopover, tipOf, w } from "./branchFixtures.ts";
import { CHIP_CONTEXT, CHIP_SLOT, FREE, branches, initView, row, startSelectors, trees, worktreeBranches } from "./worktreeFixtures.ts";

await preload(() => import("../views/branch.ts"));

let shell: FakeShell;

afterEach(() => { vi.useRealTimers(); });

async function start(handlers: Record<string, Handler>, worktree: string | null = null, size = "regular"): Promise<void> {
  shell = await startSelectors(handlers, worktree, size);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The folder the shell now looks at, as `init` repeats it after a `navigate`. */
async function lookAt(worktree: string | null, size = "regular"): Promise<void> {
  initView(shell, CHIP_SLOT, CHIP_CONTEXT, worktree, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** A notice of Git's: the selectors read the branches again. */
async function notice(): Promise<void> {
  shell.viewEvent("branch", null);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

type Option = { value: string; label: string; group?: string; icon?: string; disabled?: boolean; toggle?: { label: string; pressed: boolean } };
const options = (n: Node): Option[] => n.props.options as Option[];
const values = (n: Node): string[] => options(n).map((o) => o.value);
const chip = (): Node => branchChip(shell);
const folder = (): Node => folderChip(shell);
const rows = (): Node => folderBox(shell);
const calls = (handler: string): Record<string, unknown>[] => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
const navigations = (): unknown[] => shell.sent("navigate").map(({ t: _t, ...rest }) => rest);
/** The branches of the folder asked for: the main checkout's, or the worktree's. */
const byFolder = (args: Record<string, unknown>): unknown => ("folder" in args ? worktreeBranches() : branches());
const ALL = ["main", "wt:fix-runner", "wt:blame", "wt:old", "path:hand"];

describe("the folder selector", () => {
  it("stands beside the branch chip, lists the main checkout and the worktrees, and looks at the one picked", async () => {
    await start({ branches: byFolder, worktrees: () => trees() });
    expect(chip().props).toMatchObject({ label: "develop", icon: "git-branch", tone: "neutral" });
    expect(folder().props).toMatchObject({ label: "Main checkout", icon: "folder", tone: "neutral", caret: true, maxWidth: 12 });
    expect(tipOf(shell, folder())).toContain("Main checkout, the workspace folder: Git and Files show it.");
    expect(folderPopover(shell).props).toMatchObject({ open: false, anchor: folder().id, width: 23, compactWidth: "fill" });
    // The branch dropdown lists branches alone, and reads no worktree: their list is slow.
    await act(chip(), "press");
    expect(shell.all("ui-disclosure").map((d) => [d.props.label, d.props.detail])).toEqual([["Local branches", "2"], ["In worktrees", "1"]]);
    expect(calls("worktrees")).toHaveLength(0);
    // One dropdown at a time: the folder's closes the branch's, and reads the list.
    await act(folder(), "press");
    expect([branchPopover(shell).props.open, folderPopover(shell).props.open]).toEqual([false, true]);
    expect(calls("worktrees")).toEqual([{}]);
    expect(shell.text()).toContain("The folder the branch selector, the Git tab and Files show.");
    expect(rows().props).toMatchObject({ value: "main", check: "start" });
    expect(values(rows())).toEqual(ALL);
    await act(rows(), "change", { value: "wt:fix-runner" });
    expect(navigations()).toEqual([{ worktree: "fix-runner" }]);
    expect(folderPopover(shell).props.open).toBe(false);
    // Choosing a folder switches no branch.
    expect(shell.calls.some((c) => c.handler.startsWith("branch."))).toBe(false);
    // The shell tells the view: it reads that folder's branches, the folder chip turns accent with
    // the worktree's slug, and the branch chip shows the worktree's branch, locked.
    await lookAt("fix-runner");
    expect(calls("branches").at(-1)).toEqual({ folder: "fix-runner" });
    expect(folder().props).toMatchObject({ label: "fix-runner", icon: "folder-git-2", tone: "primary" });
    expect(tipOf(shell, folder())).toBe("Worktree .papote/work/fix-runner of “Fix runner restart” · papote/fix-runner. Git and Files show this folder. Choose Main checkout to go back.");
    expect(chip().props).toMatchObject({ label: "papote/fix-runner", icon: "lock", tone: "neutral" });
    expect(shell.textOf(chip())).toBe("↑3");
  });

  it("shows the rows it knows while the list is read, and goes back through the main checkout's", async () => {
    let answer: (v: unknown) => void = () => {};
    const worktrees: Handler = (args) => ("only" in args ? trees() : new Promise((resolve) => { answer = resolve; }));
    await start({ branches: byFolder, worktrees }, "fix-runner");
    shell.holdCalls();
    shell.event(folder(), "press");
    await shell.settle();
    expect(folderPopover(shell).props.open).toBe(true);
    // The way back never waits for git: the main checkout, and the worktree looked at.
    expect(rows().props.value).toBe("wt:fix-runner");
    expect(options(rows()).map((o) => [o.value, o.label])).toEqual([["main", "Main checkout"], ["wt:fix-runner", "Fix runner restart"]]);
    expect(shell.text()).toContain("Reading the worktrees…");
    answer(trees());
    await shell.settle();
    expect(values(rows())).toEqual(ALL);
    expect(shell.text()).not.toContain("Reading the worktrees…");
    await act(rows(), "change", { value: "main" });
    expect(navigations()).toEqual([{ worktree: null }]);
    await lookAt(null);
    expect(folder().props).toMatchObject({ label: "Main checkout", icon: "folder", tone: "neutral" });
    expect(chip().props).toMatchObject({ label: "develop", icon: "git-branch" });
    // The list read is kept: the next opening shows it at once, while it reads again.
    shell.event(folder(), "press");
    await shell.settle();
    expect(values(rows())).toEqual(ALL);
    expect(rows().props.value).toBe("main");
  });

  it("drops the answer of a read whose dropdown closed meanwhile", async () => {
    let answer: (v: unknown) => void = () => {};
    await start({ branches: byFolder, worktrees: () => new Promise((resolve) => { answer = resolve; }) });
    shell.holdCalls();
    const press = async (): Promise<void> => {
      shell.event(folder(), "press");
      await shell.settle();
    };
    await press();
    await press();
    answer(trees());
    await shell.settle();
    expect(folderPopover(shell).props.open).toBe(false);
    // Opened again it reads again: the answer that came too late was not kept.
    await press();
    expect(values(rows())).toEqual(["main"]);
    expect(shell.text()).toContain("Reading the worktrees…");
    expect(shell.refused).toEqual([]);
  });

  it("says a list not read, and puts back a choice that is no folder", async () => {
    let fail = true;
    await start({ branches: byFolder, worktrees: () => { if (fail) throw new Error("no worktrees"); return trees(); } });
    await act(folder(), "press");
    expect(shell.text()).toContain("The worktrees could not be listed.");
    expect(values(rows())).toEqual(["main"]);
    // Escape, or a press outside: the shell's `close`.
    await act(folderPopover(shell), "close", { reason: "escape" });
    expect(folderPopover(shell).props.open).toBe(false);
    fail = false;
    await act(folder(), "press");
    expect(shell.text()).not.toContain("The worktrees could not be listed.");
    expect(values(rows())).toEqual(ALL);
    await act(rows(), "change", { value: "path:hand" });
    expect([navigations(), folderPopover(shell).props.open, rows().props.value]).toEqual([[], true, "main"]);
    // The folder looked at chosen again: the dropdown closes, and nothing moves.
    await act(rows(), "change", { value: "main" });
    expect([navigations(), folderPopover(shell).props.open]).toEqual([[], false]);
  });

  it("stars a worktree: listed first under Favorites, kept with the favourite branches", async () => {
    await start({ branches: byFolder, worktrees: () => trees() }, null, "regular");
    await act(folder(), "press");
    await act(rows(), "toggle", { value: "wt:blame", pressed: true });
    expect(shell.state.get("branch.favorites")).toEqual(["wt:blame"]);
    expect(options(rows()).slice(0, 3).map((o) => [o.value, o.group, o.toggle?.pressed])).toEqual([["main", undefined, undefined], ["wt:blame", "favorites", true], ["wt:fix-runner", "worktrees", false]]);
    expect(options(rows())[1]?.toggle?.label).toBe("Remove Blame gutter colours from favorites");
    await act(rows(), "toggle", { value: "wt:blame", pressed: false });
    expect(shell.state.get("branch.favorites")).toEqual([]);
    expect(values(rows())).toEqual(ALL);
  });

  it("has a filter once the worktrees are many, a new one each opening", async () => {
    const many = Array.from({ length: 9 }, (_, i) => row({ slug: `w${i}`, path: `.papote/work/w${i}`, title: `Task ${i}`, branch: `papote/w${i}` }));
    await start({ branches: byFolder, worktrees: () => trees({ worktrees: many, total: many.length }) });
    const filter = (): Node[] => shell.all("ui-text-field", { label: "Filter worktrees" });
    expect(filter()).toHaveLength(0);
    await act(folder(), "press");
    expect(filter()).toHaveLength(1);
    expect(filter()[0]?.props).toMatchObject({ labelHidden: true, search: true, placeholder: "Filter worktrees", keyHint: "Esc" });
    await act(filter()[0] as Node, "input", { value: "task 7" });
    expect(values(rows())).toEqual(["main", "wt:w7"]);
    await act(filter()[0] as Node, "input", { value: "nothing" });
    expect(shell.text()).toContain("No worktree matches “nothing”.");
    // Closed, the field goes with what was typed; opened again, every worktree is back.
    await act(folder(), "press");
    expect(filter()).toHaveLength(0);
    await act(folder(), "press");
    expect(filter()).toHaveLength(1);
    expect(values(rows())).toHaveLength(10);
  });

  it("is not drawn while no conversation has a worktree, and comes and goes with them", async () => {
    let held = false;
    await start({ branches: () => (held ? branches() : branches({ local: FREE, localTotal: 2 })), worktrees: () => trees() });
    expect(shell.all("ui-chip")).toHaveLength(1);
    expect(folderChips(shell)).toHaveLength(0);
    // Alone, the branch chip is a standalone chip: no half of a joined block.
    expect(chip().props.join).toBeUndefined();
    // A conversation starts in a worktree of its own: the folder chip comes, joined to the branch chip.
    held = true;
    await notice();
    expect(folder().props).toMatchObject({ label: "Main checkout", caret: true, join: "end" });
    expect(chip().props.join).toBe("start");
    expect(chipsRow(shell).children.slice(0, 2)).toEqual([chip().id, folder().id]);
    await act(folder(), "press");
    expect(folderPopover(shell).props.open).toBe(true);
    // The last worktree ends while the dropdown is open: the chip goes, its dropdown with it.
    held = false;
    await notice();
    expect(folderChips(shell)).toHaveLength(0);
    // `join` is taken off (set to null), so the chip is whole again.
    expect(chip().props.join ?? null).toBeNull();
    expect(folderPopover(shell).props.open).toBe(false);
    // A chip taken out is gone for good: the next one is a new node, pressed and anchored on as the first.
    held = true;
    await notice();
    expect(tipOf(shell, folder())).toContain("Main checkout, the workspace folder");
    await act(folder(), "press");
    expect(folderPopover(shell).props).toMatchObject({ open: true, anchor: folder().id });
  });

  it("leaves the bar to the branch chip at phone width, and is offered first in the branch dropdown", async () => {
    await start({ branches: byFolder, worktrees: () => trees() }, null, "compact");
    expect(folderChips(shell)).toEqual([]);
    expect(chip().props).toMatchObject({ label: "develop", maxWidth: 9.5, tone: "neutral" });
    await act(chip(), "press");
    const offer = shell.byText("ui-button", "Folder: Main checkout…");
    expect(offer.props).toMatchObject({ icon: "folder", emphasis: "low" });
    // First in the dropdown, kept from one read to the next, for the focus.
    const stack = shell.nodes.get(branchPopover(shell).children[0] as string) as Node;
    expect(shell.textOf(shell.nodes.get(stack.children[0] as string) as Node)).toBe("Folder: Main checkout…");
    await notice();
    expect(shell.byText("ui-button", "Folder: Main checkout…").id).toBe(offer.id);
    // Its press opens the folder's dropdown in the branch dropdown's place, under the branch chip.
    await act(offer, "press");
    expect([branchPopover(shell).props.open, folderPopover(shell).props.open, folderPopover(shell).props.anchor]).toEqual([false, true, chip().id]);
    expect(values(rows())).toEqual(ALL);
    await act(rows(), "change", { value: "wt:fix-runner" });
    expect(navigations()).toEqual([{ worktree: "fix-runner" }]);
    await lookAt("fix-runner", "compact");
    // No folder chip says so there: the branch chip takes the accent, with its lock.
    expect(folderChips(shell)).toEqual([]);
    expect(chip().props).toMatchObject({ label: "papote/fix-runner", icon: "lock", tone: "primary" });
    await act(chip(), "press");
    expect(shell.byText("ui-button", "Folder: fix-runner…").props.icon).toBe("folder-git-2");
    // A wider bar: the chip comes, its dropdown anchored on it, and the row goes from the branch dropdown.
    initView(shell, CHIP_SLOT, CHIP_CONTEXT, "fix-runner", "regular");
    await shell.settle();
    expect([chip().props.maxWidth, folder().props.maxWidth, chip().props.tone]).toEqual([22, 12, "neutral"]);
    expect(folderPopover(shell).props.anchor).toBe(folder().id);
    expect(shell.all("ui-button").filter((n) => shell.textOf(n).startsWith("Folder:"))).toEqual([]);
    // And narrow again: the chip goes for good, the row is back.
    initView(shell, CHIP_SLOT, CHIP_CONTEXT, "fix-runner", "compact");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(folderChips(shell)).toEqual([]);
    expect(shell.byText("ui-button", "Folder: fix-runner…")).toBeDefined();
  });

  it("follows the locale's words", async () => {
    await start({ branches: byFolder, worktrees: () => trees() }, "fix-runner");
    await act(chip(), "press");
    // English is the one catalogue: another locale falls back to it, every word drawn again.
    shell.post({ t: "init", api: 1, slot: CHIP_SLOT, context: CHIP_CONTEXT, theme: { mode: "light", tokens: {} }, locale: "fr", size: "regular", worktree: "fix-runner" });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(folderPopover(shell).props.label).toBe("Folder shown");
    expect(rows().props.label).toBe(w.t("wt.listLabel"));
    // The open branch dropdown keeps one lock panel, its words drawn again.
    expect(shell.all("ui-callout").map((c) => c.props.title)).toEqual(["Branch locked in this worktree"]);
  });
});

describe("the branch selector in a conversation's worktree", () => {
  const lists = (): Node[] => shell.all("ui-listbox").filter((n) => n.id !== rows().id);

  it("is locked: a lock on the chip, why in its tooltip and at the top of the dropdown, every row off", async () => {
    await start({ branches: byFolder, worktrees: () => trees() }, "fix-runner");
    expect(chip().props).toMatchObject({ label: "papote/fix-runner", icon: "lock", caret: true });
    // The tooltip is the chip's description for assistive software too.
    expect(tipOf(shell, chip())).toBe("papote/fix-runner · Locked: this folder is a conversation's worktree, and its branch belongs to that conversation");
    await act(chip(), "press");
    const popover = branchPopover(shell);
    expect(popover.props).toMatchObject({ open: true, label: "Branch, locked in this worktree" });
    // The reason comes first in the dropdown, before the filter and the lists.
    const lock = shell.one("ui-callout");
    expect(lock.props).toMatchObject({ icon: "lock", title: "Branch locked in this worktree" });
    expect(shell.textOf(lock)).toContain("Switch, Create and Track are off here. Fetch, Pull and Push work. To change branch, choose Main checkout in the folder selector.");
    const stack = shell.nodes.get(popover.children[0] as string) as Node;
    const [top, next] = stack.children.map((id) => shell.nodes.get(id) as Node);
    expect(top?.children).toEqual([lock.id]);
    expect(next?.props.label).toBe("Filter branches");
    // The rows are there to be read: each list disabled, each row off with a lock and no star.
    expect(lists().length).toBeGreaterThan(0);
    expect(lists().every((n) => n.props.disabled === true)).toBe(true);
    const all = lists().flatMap(options);
    expect(all.map((o) => o.value)).toContain("local:main");
    expect(all.every((o) => o.disabled === true && o.icon === "lock" && o.toggle === undefined)).toBe(true);
    // The branch the main checkout has is said so, not as a path.
    expect(all.find((o) => o.value === "local:develop")).toMatchObject({ detail: "checked out in the main checkout" });
    expect(shell.byText("ui-button", "Create branch from here…").props.disabled).toBe(true);
    expect(shell.byText("ui-button", "Fetch").props.disabled).toBe(false);
    // The filter still searches, and its flat list is locked the same.
    // Their names say so, not what choosing a row would do.
    expect(lists().map((n) => n.props.label)).toEqual(["Favorite and recent branches, locked in this worktree", "Local branches, locked in this worktree", "Branches checked out in another worktree"]);
    await act(shell.one("ui-text-field", { label: "Filter branches" }), "input", { value: "main" });
    expect(shell.one("ui-listbox", { label: "Branches, locked in this worktree" }).props).toMatchObject({ disabled: true });
  });

  it("switches nothing for a row that came all the same, and goes back by the lock's button", async () => {
    await start({ branches: byFolder, worktrees: () => trees(), "branch.switch": () => ({ ok: true, branch: "main", list: null }), "branch.track": () => ({ ok: true, branch: "x", list: null }) }, "fix-runner");
    await act(chip(), "press");
    // The dropdown opens with the focus on the lock's button: a read that ends later keeps that
    // button, and the others under the lists, as the nodes they were.
    const kept = (): string[] => ["Back to the main checkout", "Create branch from here…", "Fetch"].map((words) => shell.byText("ui-button", words).id);
    const made = kept();
    await notice();
    expect(kept()).toEqual(made);
    const first = lists()[0] as Node;
    await act(first, "change", { value: "local:main" });
    await act(first, "change", { value: "remote:origin/x" });
    expect(shell.calls.some((c) => c.handler.startsWith("branch."))).toBe(false);
    expect(first.props.value).toBe("local:papote/fix-runner");
    expect(branchPopover(shell).props.open).toBe(true);
    await act(shell.byText("ui-button", "Back to the main checkout"), "press");
    expect(navigations()).toEqual([{ worktree: null }]);
    expect(branchPopover(shell).props.open).toBe(false);
    // On the main checkout the lock is gone, and the rows can be chosen again.
    await lookAt(null);
    await act(chip(), "press");
    expect(shell.all("ui-callout")).toEqual([]);
    expect(branchPopover(shell).props.label).toBe("Switch branch");
    expect(lists().some((n) => n.props.disabled === true)).toBe(false);
    await act(lists()[0] as Node, "change", { value: "local:main" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.switch", args: { branch: "main" } });
  });
});
