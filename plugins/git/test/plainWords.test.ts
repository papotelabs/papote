// What the person reads in plain words: Push off and why in a repository with no remote, a folder
// that is a linked worktree (its notice and the branch chip), the chip of the other states Git
// cannot read, and the status letters as Files shows them (U untracked, ! a conflict).

import { describe, expect, it, vi } from "vitest";
import { asChanges } from "../shared/types.ts";
import { chipFace } from "../views/branchModel.ts";
import { letterMeaning, shownLetter } from "../views/parts.ts";
import { words } from "../views/strings.ts";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { FakeShell, preload } from "./fakeShell.ts";

await preload(() => import("../views/pane.ts"));

const w = words("en");
let shell: FakeShell;

async function startPane(b: FakeBackend): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/pane.ts");
  shell.initPane([], "compact");
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const push = () => shell.byText("ui-button", "Push ↑2");

describe("Push in a repository with no remote", () => {
  it("is off, with why beside it", async () => {
    const b = new FakeBackend();
    b.changes = ok({}, { hasRemote: false });
    await startPane(b);
    expect(push().props.disabled).toBe(true);
    expect(shell.text()).toContain("This repository has no remote to push to.");
  });

  it("is on with a remote, or when an older backend does not say", async () => {
    for (const more of [{ hasRemote: true }, {}]) {
      const b = new FakeBackend();
      b.changes = ok({}, more);
      await startPane(b);
      expect(push().props.disabled).toBe(false);
      expect(shell.text()).not.toContain("no remote to push to");
    }
  });

  it("reads hasRemote only when it is a boolean", () => {
    const answer = { ...ok(), hasRemote: true };
    expect(asChanges(answer)).toMatchObject({ hasRemote: true });
    expect(asChanges({ ...answer, hasRemote: "yes" })).not.toHaveProperty("hasRemote");
  });
});

describe("a folder Git cannot read", () => {
  it("says a linked worktree in plain words, with the repository's folder, and no grant to ask for", async () => {
    const b = new FakeBackend();
    b.changes = { state: "linked-worktree", message: "C:/wt is a linked worktree of the repository in C:/repo, which Git cannot reach from this workspace" };
    await startPane(b);
    const text = shell.text();
    expect(text).toContain("This folder is a linked worktree");
    expect(text).toContain("set the workspace's folder to the repository's own folder, in Settings › Workspace › Folder.");
    expect(text).toContain("the repository in C:/repo");
    expect(text).not.toMatch(/grant/i);
  });

  it("says a repository whose data is in no working folder, with a regular clone as the way, never that folder to point at", async () => {
    const b = new FakeBackend();
    b.changes = { state: "git-dir-elsewhere", message: "C:/wt is a linked worktree of a repository that keeps its data in C:/r.git, outside this workspace's folder" };
    await startPane(b);
    const text = shell.text();
    expect(text).toContain("This repository keeps its data outside the workspace's folder");
    expect(text).toContain("make a regular clone of the repository");
    expect(text).toContain("keeps its data in C:/r.git");
    expect(text).not.toContain("the repository's own folder");
  });

  it("names the branch chip by what the folder is", () => {
    const name = (state: string): string => chipFace(w, { state, message: "m" } as Parameters<typeof chipFace>[1], false).name;
    expect([name("not-repository"), name("linked-worktree"), name("outside"), name("bare"), name("timeout"), name("git-dir-elsewhere")]).toEqual([
      "No repository",
      "Linked worktree",
      "Repository not read",
      "Repository not read",
      "Repository not read",
      "Repository not read",
    ]);
    expect(chipFace(w, { state: "git-dir-elsewhere", message: "m" }, false).tooltip).toBe("Repository not read · This repository keeps its data outside the workspace's folder: m");
  });
});

describe("the status letters", () => {
  it("show U for untracked and ! for a conflict, and say the same in words", () => {
    expect(["M", "A", "D", "?", "UU", "AA", "DU"].map(shownLetter)).toEqual(["M", "A", "D", "U", "!", "!", "!"]);
    expect([letterMeaning(w, "?"), letterMeaning(w, "UU")]).toEqual(["Untracked", "Conflict"]);
  });
});
