// The branch switcher: its answers' checks, the chip's face and the dropdown's rows (branchModel),
// and the view against a stand-in shell: the chip's states, a switch, a refusal with its files, a
// create, a fetch and its refusals, and an operation in progress; the favourites and recent rows
// (branchPicks), kept in the view's store, and the filter's flat list across every group.

import { afterEach, describe, expect, it, vi } from "vitest";
import { asBranches, asFetched, asPulled, asSwitched, type BranchesOk, type LocalBranch } from "../shared/branches.ts";
import type { Pushed } from "../shared/types.ts";
import { chipFace, fetchNote, localOption, localValue, matches, operationTitle, parseValue, refusalBox } from "../views/branchModel.ts";
import { CHANGES_ROUTE, pulledWords, pushedWords } from "../views/branchView.ts";
import { HISTORY_MAX, RECENT_SHOWN, recentValues, starred, used, valueList } from "../views/branchPicks.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { words } from "../views/strings.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";

await preload(() => import("../views/branch.ts"));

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

async function start(handlers: Record<string, Handler>, size = "regular", kept: ReadonlyMap<string, unknown> = new Map()): Promise<void> {
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  shell = new FakeShell(handlers);
  for (const [k, v] of kept) shell.state.set(k, v);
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
type Option = { value: string; group?: string; disabled?: boolean; detail?: string; toggle?: { label: string; pressed: boolean } };
const options = (n: Node): Option[] => n.props.options as Option[];
const values = (n: Node): string[] => options(n).map((o) => o.value);
const picks = (): Node => shell.one("ui-listbox", { label: w.t("br.picksLabel") });
const section = (label: "br.localLabel" | "br.remoteLabel" | "br.lockedLabel"): Node => shell.one("ui-listbox", { label: w.t(label) });
const allOptions = (): Option[] => shell.all("ui-listbox").flatMap(options);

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
    // The top list: no favourite yet, the current branch first, then the last committed to.
    const top = picks();
    expect(top.props).toMatchObject({ value: "local:main", mono: true, check: "start" });
    expect(top.props.groups).toEqual([
      { key: "favorites", label: "Favorites", trailing: "0" },
      { key: "recent", label: "Recent", trailing: "last used" },
    ]);
    expect(values(top)).toEqual(["local:main", "local:release/0.4", "local:spike/wasm-component-model-async-exports"]);
    expect(options(top)[0]).toMatchObject({ group: "recent", toggle: { label: "Add main to favorites", pressed: false } });
    // The rest in sections, folded, each with its count; the branch held by a worktree in Worktrees.
    expect(shell.all("ui-disclosure").map((d) => [d.props.label, d.props.detail, d.props.open])).toEqual([
      ["Local branches", "3", false],
      ["Worktrees", "1", false],
      ["Remote branches", "1", false],
    ]);
    expect(values(section("br.lockedLabel"))).toEqual(["local:fix/runner-restart"]);
    const remote = options(section("br.remoteLabel"))[0];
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
    await act(picks(), "change", { value: "local:release/0.4" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.switch", args: { branch: "release/0.4" } });
    expect(shell.one("ui-callout", { tone: "danger" }).props.title).toBe("Can't switch to release/0.4");
    expect(shell.text()).toContain("runner.toml");
    expect(picks().props.value).toBe("local:main");
    expect(shell.byText("ui-link", "Open them in Git › Changes").props.href).toBe(CHANGES_ROUTE);
    // A refused switch is no use.
    expect(shell.state.has("branch.recent")).toBe(false);
    refuse = false;
    await act(section("br.localLabel"), "change", { value: "local:release/0.4" });
    expect(shell.one("ui-popover").props.open).toBe(false);
    expect(chip().props.label).toBe("release/0.4");
    expect(shell.textOf(chip())).toBe("↓2");
    expect(shell.state.get("branch.recent")).toEqual(["local:release/0.4"]);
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
    expect(allOptions().filter((o) => o.value !== "local:main").every((o) => o.disabled)).toBe(true);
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
    expect(values(picks())).toHaveLength(3);
    expect(shell.all("ui-disclosure")).toHaveLength(3);
    await act(section("br.remoteLabel"), "change", { value: "remote:origin/fix/ci-cache" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.track", args: { ref: "origin/fix/ci-cache" } });
    expect(shell.one("ui-popover").props.open).toBe(false);
    // The new local branch it made is the latest use.
    expect(shell.state.get("branch.recent")).toEqual(["local:fix/ci-cache"]);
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
  // The chip's holder is the first row of the tree; the dropdown draws rows of its own.
  const rightClick = (): Promise<void> => act(shell.all("ui-row")[0] as Node, "contextmenu", { x: 10, y: 20, via: "mouse" });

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
    expect(toasts()).toEqual(["Published main to origin"]);
  });

  const toasts = (): string[] => shell.messages.filter((m) => (m as { t?: string }).t === "toast").map((m) => (m as unknown as { text: string }).text);
  const pushed = (more: Record<string, unknown> = {}) => ({ ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: false, upstream: "origin/main", upstreamSet: false, list: list({ ahead: 0 }), ...more });

  it("says in a toast what a pull and a push came to", async () => {
    let pulled = 2;
    let upToDate = false;
    await start({
      branches: () => list(),
      pull: () => ({ ok: true, branch: "main", upstream: "origin/main", pulled, made: pulled === 0 ? null : "rebase", list: list({ behind: 0 }) }),
      push: () => pushed({ upToDate }),
    });
    await rightClick();
    await act(item("Rebase"), "select");
    expect(toasts()).toEqual(["Pulled 2 commits from origin/main (rebased)"]);
    pulled = 0;
    await rightClick();
    await act(item("Merge"), "select");
    pulled = 1;
    await rightClick();
    await act(item("Fast-forward only"), "select");
    expect(toasts().slice(1)).toEqual(["main is up to date with origin/main", "Pulled 1 commit from origin/main (rebased)"]);
    await rightClick();
    await act(item("Push ↑3"), "select");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: {} });
    upToDate = true;
    await rightClick();
    await act(item("Push"), "select");
    expect(toasts().slice(3)).toEqual(["Pushed main to origin", "main is already on origin"]);
  });

  it("fetches from the menu with a toast, and opens the dropdown on a refusal", async () => {
    let refuse = false;
    await start({
      branches: () => list(),
      fetch: () => (refuse
        ? { ok: false, reason: "host-not-granted", message: "403", remote: "origin" }
        : { ok: true, remote: "origin", new: [], updated: [], gone: [], behind: [], list: list() }),
    });
    await rightClick();
    await act(item("Fetch"), "select");
    expect(toasts()).toHaveLength(1);
    expect(shell.one("ui-popover").props.open).toBe(false);
    refuse = true;
    await rightClick();
    await act(item("Fetch"), "select");
    expect(shell.one("ui-popover").props.open).toBe(true);
    expect(shell.one("ui-callout", { tone: "danger" }).props.title).toBe("Can't fetch origin");
  });

  it("opens the dropdown on a push refused, with the backend's sentence", async () => {
    await start({ branches: () => list(), push: () => ({ ok: false, reason: "no-remote", message: "no remote to push to" }) });
    await rightClick();
    await act(item("Push ↑3"), "select");
    expect(shell.one("ui-popover").props.open).toBe(true);
    expect(shell.one("ui-callout").props.title).toBe("Can't push main");
    expect(shell.text()).toContain("no remote to push to");
    expect(toasts()).toEqual([]);
  });

  it("opens the dropdown on a pull stopped by conflicts, saying where to resolve them", async () => {
    await start({ branches: () => list(), pull: () => ({ ok: false, reason: "conflicts", message: "CONFLICT" }) });
    await rightClick();
    await act(item("Merge"), "select");
    expect(shell.text()).toContain("The pull stopped on conflicts");
  });

  it("opens the dropdown on a pull or push whose answer is not one", async () => {
    await start({ branches: () => list(), pull: () => ({ ok: "maybe" }), push: () => "nope" });
    await rightClick();
    await act(item("Merge"), "select");
    expect(shell.one("ui-popover").props.open).toBe(true);
    expect(toasts()).toEqual([]);
  });

  it("opens New branch… in the dropdown on its name field, and Refresh reads the list again", async () => {
    await start({ branches: () => list() });
    await rightClick();
    await act(item("New branch…"), "select");
    expect(shell.all("ui-menu")).toHaveLength(0);
    expect(shell.one("ui-popover").props.open).toBe(true);
    expect(shell.text()).toContain("New branch, from main at 4e1c2a9");
    const reads = (): number => shell.calls.filter((c) => c.handler === "branches").length;
    const before = reads();
    await rightClick();
    await act(item("Refresh"), "select");
    expect(reads()).toBe(before + 1);
  });

  it("takes the menu away when it closes, and shows one at a time, closing the dropdown", async () => {
    await start({ branches: () => list() });
    await rightClick();
    await act(shell.one("ui-menu"), "close");
    expect(shell.all("ui-menu")).toHaveLength(0);
    await openIt();
    expect(shell.one("ui-popover").props.open).toBe(true);
    await rightClick();
    expect(shell.one("ui-popover").props.open).toBe(false);
    await rightClick();
    expect(shell.all("ui-menu")).toHaveLength(1);
  });

  it("greys what cannot run: during a rebase and with no remote, New branch too", async () => {
    await start({ branches: () => list({ operation: { kind: "rebase", step: 2, total: 5, branch: null, onto: null } }) });
    await rightClick();
    expect(entries()).toEqual(["Fetch", "Pull (off)", "Push ↑3 (off)", "New branch… (off)", "Refresh"]);
    await act(item("Pull"), "select");
    expect(shell.calls.some((c) => c.handler === "pull")).toBe(false);
  });

  it("greys Fetch with no remote, and Push on a branch with no upstream and no remote to publish to", async () => {
    await start({ branches: () => list({ upstream: null, ahead: null, behind: null, remotes: [] }) });
    await rightClick();
    expect(entries()).toEqual(["Fetch (off)", "Pull (off)", "Publish branch (off)", "New branch…", "Refresh"]);
  });

  it("names Pull and Push plainly when the branch is level with its upstream", async () => {
    await start({ branches: () => list({ ahead: 0, behind: 0 }) });
    await rightClick();
    expect(entries().filter((e) => /^(Pull|Push)/.test(e))).toEqual(["Pull", "Push"]);
  });
});

describe("what a pull and a push answer", () => {
  it("reads a pull's answer, its refusal, and a how it does not know as none", () => {
    expect(asPulled({ ok: true, branch: "main", upstream: "origin/main", pulled: 2, made: "merge", list: list() })).toMatchObject({ made: "merge", pulled: 2 });
    expect(asPulled({ ok: true, branch: "main", upstream: "origin/main", pulled: 0, made: "squash", list: null })).toEqual({ ok: true, branch: "main", upstream: "origin/main", pulled: 0, made: null, list: null });
    expect(asPulled({ ok: false, reason: "diverged", message: "m" })).toMatchObject({ ok: false, reason: "diverged" });
    expect(asPulled({ ok: true, branch: "main", upstream: "origin/main" })).toBeNull();
    expect(asPulled({ ok: "yes" })).toBeNull();
    expect(asPulled(null)).toBeNull();
  });

  it("words a pull and a push that worked", () => {
    const pulled = (n: number, made: "fast-forward" | "merge" | "rebase" | null) => pulledWords(w, { ok: true, branch: "main", upstream: "origin/main", pulled: n, made, list: null });
    expect(pulled(0, null)).toBe("main is up to date with origin/main");
    expect(pulled(1, "fast-forward")).toBe("Pulled 1 commit from origin/main (fast-forward)");
    expect(pulled(3, "merge")).toBe("Pulled 3 commits from origin/main (merged)");
    expect(pulled(2, null)).toBe("Pulled 2 commits from origin/main (fast-forward)");
    const push = (more: Partial<Pushed>) => pushedWords(w, { ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: false, upstream: "origin/main", upstreamSet: false, ...more });
    expect(push({})).toBe("Pushed main to origin");
    expect(push({ upstreamSet: true })).toBe("Published main to origin");
    expect(push({ upToDate: true })).toBe("main is already on origin");
  });

  it("explains a pull's conflicts, and leaves a pull's or a push's no-remote to the backend's sentence", () => {
    const conflicts = refusalBox(w, { kind: "pull", target: "main" }, { ok: false, reason: "conflicts", message: "CONFLICT" });
    expect(conflicts.text).toContain("The pull stopped on conflicts");
    const noRemote = { ok: false, reason: "no-remote", message: "nothing to push to" } as const;
    expect(refusalBox(w, { kind: "push", target: "main" }, noRemote).text).toBe("nothing to push to");
    expect(refusalBox(w, { kind: "pull", target: "main" }, noRemote).text).toBe("nothing to push to");
    expect(refusalBox(w, { kind: "fetch", target: "origin" }, noRemote).text).not.toBe("nothing to push to");
  });
});
const SPIKE = "local:spike/wasm-component-model-async-exports";

function trees(): WorktreesOk {
  const row = { slug: "fix-runner-restart-race", path: ".papote/work/fix-runner-restart-race", conversation: "c_1", title: "Fix runner restart race", branch: "fix/runner-restart", ahead: 3, changed: 0, gone: false };
  return { state: "ok", main: { branch: "main", detached: false, head: "4e1c2a9", ahead: 3, behind: 1 }, worktrees: [row], total: 1 };
}

describe("favourites and recent branches", () => {
  it("keeps the five last used, latest first, never a favourite, a branch gone or one twice", () => {
    const many = Array.from({ length: 8 }, (_, i) => local(`b${i}`, { date: `2026-11-2${i}T09:00:00Z` }));
    const b = list({ local: [local("main", { current: true }), ...many], localTotal: 9 });
    let history: string[] = [];
    for (const name of ["b1", "b2", "b3", "b4", "b5", "b6"]) history = used(history, localValue(name));
    expect(history.slice(0, 2)).toEqual(["local:b6", "local:b5"]);
    expect(recentValues(history, [], b, null)).toEqual(["local:main", "local:b6", "local:b5", "local:b4", "local:b3"]);
    expect(recentValues(used(history, "local:b2"), [], b, null)).toEqual(["local:main", "local:b2", "local:b6", "local:b5", "local:b4"]);
    expect(recentValues(history, ["local:b5", "local:main"], b, null)).toEqual(["local:b6", "local:b4", "local:b3", "local:b2", "local:b1"]);
    expect(recentValues(["local:gone", ...history], [], b, null)).not.toContain("local:gone");
    // No use yet: the current branch, then the ones last committed to.
    expect(recentValues([], [], b, null)).toEqual(["local:main", "local:b7", "local:b6", "local:b5", "local:b4"]);
    expect(recentValues([], [], b, null)).toHaveLength(RECENT_SHOWN);
    expect(used(Array.from({ length: 30 }, (_, i) => `local:x${i}`), "local:y")).toHaveLength(HISTORY_MAX);
  });

  it("reads back only the values it can draw, and stars in order", () => {
    expect(valueList(["local:a", "local:a", 3, "nothing", "wt:x", "remote:origin/b", "main"], 10)).toEqual(["local:a", "wt:x", "remote:origin/b"]);
    expect(valueList("local:a", 10)).toEqual([]);
    expect(starred(["local:a"], "local:b", true)).toEqual(["local:a", "local:b"]);
    expect(starred(["local:a", "local:b"], "local:a", false)).toEqual(["local:b"]);
  });

  it("stars a branch, keeps it across a restart, and leaves it out of Recent", async () => {
    await start({ branches: () => list() });
    await openIt();
    await act(section("br.localLabel"), "toggle", { value: "local:release/0.4", pressed: true });
    expect(shell.state.get("branch.favorites")).toEqual(["local:release/0.4"]);
    expect(options(picks()).map((o) => [o.value, o.group, o.toggle?.pressed])).toEqual([
      ["local:release/0.4", "favorites", true],
      ["local:main", "recent", false],
      [SPIKE, "recent", false],
    ]);
    expect(options(section("br.localLabel")).find((o) => o.value === "local:release/0.4")?.toggle).toEqual({ label: "Remove release/0.4 from favorites", pressed: true });
    // Papote starts again: the view reads its favourites back.
    await start({ branches: () => list() }, "regular", new Map(shell.state));
    await openIt();
    expect(values(picks())).toEqual(["local:release/0.4", "local:main", SPIKE]);
    // Unstarred from the top list: back among the recent ones.
    await act(picks(), "toggle", { value: "local:release/0.4", pressed: false });
    expect(shell.state.get("branch.favorites")).toEqual([]);
    expect(options(picks()).every((o) => o.group === "recent")).toBe(true);
  });

  it("searches every branch and worktree in one flat list while a filter is typed", async () => {
    await start({ branches: () => list(), worktrees: () => trees() }, "regular", new Map([["branch.favorites", ["local:fix/runner-restart"]]]));
    await openIt();
    expect(values(picks())[0]).toBe("local:fix/runner-restart");
    expect(shell.one("ui-listbox", { label: w.t("wt.listLabel") }).props.value).toBe("main");
    await act(shell.one("ui-text-field", { labelHidden: true }), "input", { value: "fix" });
    expect(shell.all("ui-disclosure")).toHaveLength(0);
    expect(shell.all("ui-listbox")).toHaveLength(1);
    const flat = shell.one("ui-listbox", { label: w.t("br.listLabel") });
    expect(values(flat)).toEqual(["local:fix/runner-restart", "wt:fix-runner-restart-race", "remote:origin/fix/ci-cache"]);
    expect(flat.props.groups).toEqual([
      { key: "local", label: "Local branches", trailing: "1" },
      { key: "worktrees", label: "Worktrees", trailing: "1" },
      { key: "remote", label: "Remote branches", trailing: "without a local one" },
    ]);
    expect(options(flat)[0]?.toggle?.pressed).toBe(true);
    // A worktree opened from the list is a use too.
    await act(flat, "change", { value: "wt:fix-runner-restart-race" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ worktree: "fix-runner-restart-race" });
    expect(shell.state.get("branch.recent")).toEqual(["wt:fix-runner-restart-race"]);
  });
});
