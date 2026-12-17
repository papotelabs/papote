// The branch switcher: its answers' checks, the chip's face and the dropdown's rows (branchModel),
// and the view against a stand-in shell: the chip's states, a switch, a refusal with its files, a
// create, a fetch and its refusals, and an operation in progress.

import { afterEach, describe, expect, it, vi } from "vitest";
import { asBranches, asFetched, asSwitched, type BranchesOk, type LocalBranch } from "../shared/branches.ts";
import { chipFace, fetchNote, localOption, matches, operationTitle, parseValue, refusalBox } from "../views/branchModel.ts";
import { CHANGES_ROUTE } from "../views/branchView.ts";
import { words } from "../views/strings.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

const w = words("en");
const NOW = Date.parse("2026-11-27T12:00:00Z");

function local(name: string, more: Partial<LocalBranch> = {}): LocalBranch {
  return { name, current: false, head: "4e1c2a9", date: "2026-11-27T10:00:00Z", upstream: `origin/${name}`, upstreamGone: false, ahead: 0, behind: 0, worktree: null, ...more };
}

function list(more: Partial<BranchesOk> = {}): BranchesOk {
  return {
    state: "ok",
    branch: "main",
    detached: false,
    unborn: false,
    head: "4e1c2a9",
    upstream: "origin/main",
    ahead: 3,
    behind: 1,
    dirty: true,
    operation: null,
    local: [
      local("main", { current: true, ahead: 3, behind: 1 }),
      local("release/0.4", { behind: 2 }),
      local("spike/wasm-component-model-async-exports", { upstream: null, ahead: null, behind: null }),
      local("fix/runner-restart", { ahead: 3, upstream: null, worktree: { path: ".papote/work/fix-runner-restart-race", inWorkspace: true, papote: true, slug: "fix-runner-restart-race" } }),
    ],
    localTotal: 4,
    remote: [{ ref: "origin/fix/ci-cache", remote: "origin", name: "fix/ci-cache", date: "2026-11-27T07:00:00Z" }],
    remoteTotal: 1,
    remotes: [{ name: "origin", url: "https://github.com/x/y", lastFetch: "2026-11-27T11:48:00Z" }],
    ...more,
  };
}

describe("the answers' checks", () => {
  it("reads a list, and refuses a broken one", () => {
    expect(asBranches(list())).toEqual(list());
    expect(asBranches({ state: "not-repository", message: "no" })).toEqual({ state: "not-repository", message: "no" });
    expect(asBranches({ ...list(), local: [{ name: 3 }] })).toBeNull();
    expect(asBranches({ ...list(), operation: { kind: 1 } })).toBeNull();
  });

  it("reads a write's answer or its refusal", () => {
    expect(asSwitched({ ok: true, branch: "x", list: list() })).toMatchObject({ ok: true, branch: "x" });
    expect(asSwitched({ ok: false, reason: "overwrite", message: "m", files: [{ path: "a", untracked: true }], filesTotal: 3 })).toEqual({
      ok: false, reason: "overwrite", message: "m", files: [{ path: "a", untracked: true }], filesTotal: 3,
    });
    expect(asFetched({ ok: true, remote: "origin", new: ["a"], updated: [], gone: [], behind: [{ branch: "main", behind: 1, was: 0 }] })).toMatchObject({ remote: "origin", new: ["a"] });
    expect(asSwitched({ ok: "yes" })).toBeNull();
  });
});

describe("the chip and the rows", () => {
  it("shows the counts, the whole name, and says detached and an operation", () => {
    expect(chipFace(w, list(), false)).toMatchObject({ name: "main", counts: "↑3 ↓1", op: null, icon: "git-branch", mono: true, dashed: false });
    expect(chipFace(w, list(), false).tooltip).toBe("main · tracks origin/main · 3 ahead, 1 behind · uncommitted changes");
    expect(chipFace(w, list({ ahead: 0, behind: 0, dirty: false }), false)).toMatchObject({ counts: null, tooltip: "main · level with origin/main" });
    const long = "spike/wasm-component-model-async-exports";
    expect(chipFace(w, list({ branch: long }), false).name).toBe(long);
    expect(chipFace(w, list({ detached: true, branch: null }), false)).toMatchObject({ name: "4e1c2a9", counts: "detached", tone: "neutral", dashed: true });
    expect(chipFace(w, list({ operation: { kind: "rebase", step: 2, total: 5, branch: null, onto: null } }), false)).toMatchObject({ op: "rebasing 2/5", counts: null, icon: "triangle-alert", tone: "warning", dashed: false });
    expect(chipFace(w, list({ operation: { kind: "merge", step: null, total: null, branch: null, onto: null } }), false).op).toBe("merging");
    expect(chipFace(w, { state: "not-repository", message: "m" }, false)).toMatchObject({ name: "No repository", mono: false });
  });

  it("shows the branch being rebased, not the detached hash, in the chip and the panel's title", () => {
    const rebasing = (onto: string | null) => list({ detached: true, branch: null, operation: { kind: "rebase", step: 2, total: 5, branch: "fix/ci-cache", onto } });
    expect(chipFace(w, rebasing("main"), false)).toMatchObject({ name: "fix/ci-cache", op: "rebasing 2/5", counts: null, tone: "warning" });
    expect(chipFace(w, rebasing("main"), false).tooltip).toBe("fix/ci-cache · rebasing 2/5 · uncommitted changes");
    expect(operationTitle(w, rebasing("main"))).toBe("Rebasing fix/ci-cache onto main");
    expect(operationTitle(w, rebasing(null))).toBe("Rebasing fix/ci-cache");
    const unknown = list({ detached: true, branch: null, operation: { kind: "rebase", step: null, total: null, branch: null, onto: null } });
    expect(chipFace(w, unknown, false).name).toBe("4e1c2a9");
    expect(operationTitle(w, unknown)).toBe("A rebase is in progress on 4e1c2a9");
    expect(asBranches({ ...list(), operation: { kind: "rebase", step: 1, total: 2 } })).toMatchObject({ operation: { branch: null, onto: null } });
  });

  it("checks the current branch, locks one in a conversation's worktree, and filters by words", () => {
    const [main, , spike, locked] = list().local as [LocalBranch, LocalBranch, LocalBranch, LocalBranch];
    expect(localOption(w, main, false)).toEqual({ value: "local:main", label: "main", group: "local", detail: "origin/main", trailing: "↑3 ↓1" });
    expect(parseValue("remote:origin/x")).toEqual({ kind: "remote", name: "origin/x" });
    expect(parseValue("local:origin/x")).toEqual({ kind: "local", name: "origin/x" });
    expect(parseValue("origin/x")).toBeNull();
    expect(localOption(w, spike, false).detail).toBe("no upstream");
    expect(localOption(w, locked, false)).toMatchObject({ icon: "lock", disabled: true, detail: "in the worktree of the conversation “fix runner restart race”" });
    expect(localOption(w, spike, true).disabled).toBe(true);
    expect(matches("wasm ASYNC", spike.name)).toBe(true);
    expect(matches("wasm sync2", spike.name)).toBe(false);
    expect(fetchNote(w, list(), NOW)).toBe("origin · 12 min. ago");
    expect(fetchNote(w, list({ remotes: [] }), NOW)).toBe("no remote");
  });

  it("says a refusal plainly, with the files of an overwrite", () => {
    const files = Array.from({ length: 10 }, (_, i) => ({ path: `f${i}`, untracked: i === 0 }));
    const box = refusalBox(w, { kind: "switch", target: "release/0.4" }, { ok: false, reason: "overwrite", message: "m", files, filesTotal: 12 });
    expect(box).toMatchObject({ title: "Can't switch to release/0.4", changes: true, more: 4 });
    expect(box.files[0]).toBe("f0 (untracked)");
    const creds = refusalBox(w, { kind: "fetch", target: "origin" }, { ok: false, reason: "credentials", message: "git said", remote: "origin" });
    expect(creds.text).toContain("Signing in to a remote comes in a later version");
    expect(creds.detail).toBeNull();
    expect(refusalBox(w, { kind: "fetch", target: "origin" }, { ok: false, reason: "unreachable", message: "git said" }).detail).toBe("git said");
  });
});

// The view, run against the stand-in shell.
let shell: FakeShell;

async function start(handlers: Record<string, Handler>, size = "regular"): Promise<void> {
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/branch.ts");
  shell.post({ t: "init", api: 1, slot: "shell.status", context: { id: "branch" }, theme: { mode: "light", tokens: {} }, locale: "en", size });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(() => { vi.useRealTimers(); });

const chip = (): Node => shell.one("ui-chip");
const openIt = (): Promise<void> => act(chip(), "press");

describe("the branch switcher", () => {
  it("draws the chip with the counts and its tooltip, and opens the dropdown reading the list again", async () => {
    await start({ branches: () => list() });
    expect(chip().props).toMatchObject({ label: "main", mono: true, dashed: false, maxWidth: 16, icon: "git-branch" });
    expect(shell.textOf(chip())).toBe("↑3 ↓1");
    expect(shell.one("ui-text-field", { labelHidden: true }).props.placeholder).toBe("Filter branches");
    expect(shell.one("ui-tooltip").props.text).toContain("tracks origin/main");
    expect(shell.one("ui-popover").props.open).toBe(false);
    await openIt();
    expect(shell.one("ui-popover").props.open).toBe(true);
    expect(shell.calls.filter((c) => c.handler === "branches")).toHaveLength(2);
    const list_ = shell.one("ui-listbox");
    expect(list_.props).toMatchObject({ value: "local:main", mono: true, check: "start" });
    expect(list_.props.groups).toEqual([
      { key: "local", label: "Local branches", trailing: "4" },
      { key: "remote", label: "Remote branches", trailing: "without a local one" },
    ]);
    const remote = (list_.props.options as { group: string; detail: string; icon?: string; trailing?: string }[]).find((o) => o.group === "remote");
    expect(remote).toMatchObject({ detail: "new local fix/ci-cache, tracking it", icon: "globe" });
    expect(shell.one("ui-popover").props).toMatchObject({ width: 23, compactWidth: "fill" });
    expect(shell.one("ui-text-field", { labelHidden: true }).props).toMatchObject({ search: true, keyHint: "Esc" });
    expect(shell.text()).toContain("main at 4e1c2a9");
    expect(shell.text()).toContain("origin · 12 min. ago");
  });

  it("switches, and shows a refusal with its files and the way to Changes", async () => {
    let refuse = true;
    await start({
      branches: () => list(),
      "branch.switch": (args) => (refuse
        ? { ok: false, reason: "overwrite", message: "m", files: [{ path: "runner.toml", untracked: false }], filesTotal: 1 }
        : { ok: true, branch: args.branch, list: list({ branch: "release/0.4", ahead: 0, behind: 2 }) }),
    });
    await openIt();
    await act(shell.one("ui-listbox"), "change", { value: "local:release/0.4" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.switch", args: { branch: "release/0.4" } });
    expect(shell.one("ui-callout", { tone: "danger" }).props.title).toBe("Can't switch to release/0.4");
    expect(shell.text()).toContain("runner.toml");
    expect(shell.one("ui-listbox").props.value).toBe("local:main");
    expect(shell.one("ui-callout", { tone: "danger" }).props.title).toBe("Can't switch to release/0.4");
    expect(shell.byText("ui-link", "Open them in Git › Changes").props.href).toBe(CHANGES_ROUTE);
    refuse = false;
    await act(shell.one("ui-listbox"), "change", { value: "local:release/0.4" });
    expect(shell.one("ui-popover").props.open).toBe(false);
    expect(chip().props.label).toBe("release/0.4");
    expect(shell.textOf(chip())).toBe("↓2");
  });

  it("creates a branch from here through its name field", async () => {
    await start({ branches: () => list(), "branch.create": (args) => ({ ok: true, branch: args.name, list: list({ branch: String(args.name), upstream: null, ahead: null, behind: null }) }) });
    await openIt();
    await act(shell.byText("ui-button", "Create branch from here…"), "press");
    expect(shell.text()).toContain("New branch, from main at 4e1c2a9");
    expect(shell.one("ui-panel", { tone: "primary" })).toBeDefined();
    const field = shell.one("ui-text-field", { label: "New branch name" });
    await act(field, "submit", { value: "fix/blame" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.create", args: { name: "fix/blame" } });
    expect(chip().props.label).toBe("fix/blame");
    expect(shell.textOf(chip())).toBe("");
  });

  it("fetches, says what it got, and maps a refusal to plain words", async () => {
    let refuse = false;
    await start({
      branches: () => list(),
      fetch: () => (refuse
        ? { ok: false, reason: "host-not-granted", message: "403", remote: "origin" }
        : { ok: true, remote: "origin", new: ["fix/ci-cache"], updated: [], gone: [], behind: [{ branch: "main", behind: 1, was: 0 }], list: list() }),
    });
    await openIt();
    await act(shell.byText("ui-button", "Fetch"), "press");
    expect(shell.text()).toContain("✓ Fetched origin just now: main ↓1, 1 new branch");
    expect(shell.one("ui-popover").props.open).toBe(true);
    refuse = true;
    await act(shell.byText("ui-button", "Fetch"), "press");
    expect(shell.one("ui-callout", { tone: "danger" }).props.title).toBe("Can't fetch origin");
    expect(shell.text()).toContain("not in Git's network permission");
  });

  it("turns switching and create off during a rebase, Fetch still on", async () => {
    await start({ branches: () => list({ operation: { kind: "rebase", step: 2, total: 5, branch: null, onto: null } }) });
    expect(chip().props).toMatchObject({ label: "main", tone: "warning" });
    expect(shell.textOf(chip())).toBe("rebasing 2/5");
    await openIt();

    expect(shell.one("ui-callout", { tone: "warning" }).props.title).toBe("A rebase is in progress on main");
    expect(shell.text()).toContain("2 of 5 commits applied.");
    const options = shell.one("ui-listbox").props.options as { value: string; disabled?: boolean }[];
    expect(options.filter((o) => o.value !== "local:main").every((o) => o.disabled)).toBe(true);
    expect(shell.byText("ui-button", "Create branch from here…").props.disabled).toBe(true);
    expect(shell.byText("ui-button", "Fetch").props.disabled).toBe(false);
  });

  it("hides the counts and narrows the chip at phone width", async () => {
    await start({ branches: () => list() }, "compact");
    expect(chip().props.maxWidth).toBe(9.5);
    expect(shell.textOf(chip())).toBe("");
    shell.post({ t: "init", api: 1, slot: "shell.status", context: { id: "branch" }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" });
    await shell.settle();
    expect(chip().props.maxWidth).toBe(16);
    expect(shell.textOf(chip())).toBe("↑3 ↓1");
  });

  it("shows only the branch and the warning icon of a rebase at phone width, the step in the tooltip", async () => {
    const rebasing = () => list({ detached: true, branch: null, operation: { kind: "rebase", step: 2, total: 5, branch: "fix/ci-cache", onto: "main" } });
    await start({ branches: rebasing }, "compact");
    expect(chip().props).toMatchObject({ label: "fix/ci-cache", icon: "triangle-alert", tone: "warning" });
    expect(shell.textOf(chip())).toBe("");
    expect(shell.one("ui-tooltip").props.text).toContain("rebasing 2/5");
  });

  it("checks out a remote branch and resets the filter on an empty input", async () => {
    await start({ branches: () => list(), "branch.track": (args) => ({ ok: true, branch: "fix/ci-cache", list: list({ branch: String(args.ref).slice(7) }) }) });
    await openIt();
    const filter = shell.one("ui-text-field", { labelHidden: true });
    await act(filter, "input", { value: "nothing-like-it" });
    expect(shell.text()).toContain("No branch matches");
    await act(filter, "input", { value: "" });
    expect(shell.one("ui-listbox").props.options as unknown[]).toHaveLength(5);
    await act(shell.one("ui-listbox"), "change", { value: "remote:origin/fix/ci-cache" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.track", args: { ref: "origin/fix/ci-cache" } });
    expect(shell.one("ui-popover").props.open).toBe(false);
  });

  it("reads again on the notices branch and changes", async () => {
    await start({ branches: () => list() });
    shell.viewEvent("branch", { method: "branch.switch" });
    shell.viewEvent("changes", { fingerprint: "x" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "branches")).toHaveLength(3);
  });
});

describe("the chip's right-click menu", () => {
  const entries = (): string[] => shell.all("ui-menu-item").map((n) => `${String(n.props.label)}${n.props.disabled === true ? " (off)" : ""}`);
  const item = (label: string): Node => shell.one("ui-menu-item", { label });
  const rightClick = (): Promise<void> => act(shell.one("ui-row"), "contextmenu", { x: 10, y: 20, via: "mouse" });

  it("offers Fetch, Pull with its three ways, Push, New branch and Refresh", async () => {
    await start({ branches: () => list() });
    await rightClick();
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 10, y: 20 } });
    expect(entries()).toEqual(["Fetch", "Pull ↓1", "Fast-forward only", "Merge", "Rebase", "Push ↑3", "New branch…", "Refresh"]);
  });

  it("pulls the way chosen, closes, and opens the dropdown on a refusal", async () => {
    let refuse = false;
    await start({
      branches: () => list(),
      pull: () => (refuse ? { ok: false, reason: "diverged", message: "main and origin/main both have commits of their own" } : { ok: true, branch: "main", upstream: "origin/main", pulled: 1, made: "merge", list: list({ behind: 0 }) }),
    });
    await rightClick();
    await act(item("Merge"), "select");
    expect(shell.calls.at(-1)).toEqual({ handler: "pull", args: { mode: "merge" } });
    expect(shell.all("ui-menu")).toHaveLength(0);
    expect(shell.one("ui-popover").props.open).toBe(false);
    refuse = true;
    await rightClick();
    await act(item("Rebase"), "select");
    expect(shell.calls.at(-1)).toEqual({ handler: "pull", args: { mode: "rebase" } });
    expect(shell.one("ui-popover").props.open).toBe(true);
    expect(shell.one("ui-callout").props.title).toBe("Can't pull into main");
    expect(shell.text()).toContain("both have commits of their own");
  });

  it("publishes a branch with no upstream, and greys Pull", async () => {
    await start({ branches: () => list({ upstream: null, ahead: null, behind: null }), push: () => ({ ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: true, upstream: "origin/main", upstreamSet: true }) });
    await rightClick();
    expect(entries()).toEqual(["Fetch", "Pull (off)", "Publish branch", "New branch…", "Refresh"]);
    await act(item("Publish branch"), "select");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: { setUpstream: true } });
  });
});
