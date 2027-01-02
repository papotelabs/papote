// The Review pane's rows and its reads that fail (views/reviewTree.ts, reviewRail.ts, review.ts):
// a row gives the name the room (the status letter is its decoration, whose tooltip names the
// status, the full path and the old one; no counts while the pane is compact), a viewed row keeps
// its contrast and says Viewed by a named dot, and a folder Git cannot read here, or branches not
// read, end the spinner with what the tab says, and no toast for a read nobody asked for.

import { describe, expect, it } from "vitest";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { QUERY, act, range, rowOf, startRail } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/review.ts"));

const FILES = [rowOf("docs/a.ts", "reviewed", { added: 3, removed: 0 }), rowOf("docs/new.ts", "unreviewed", { letter: "R100", from: "docs/old.ts", added: 2, removed: 1 })];

const item = (shell: FakeShell, label: string): Node => shell.find("ui-list-item", (n) => n.props.label === label);
const kids = (shell: FakeShell, n: Node): Node[] => n.children.map((id) => shell.nodes.get(id)).filter((k): k is Node => k !== undefined);
const kidTags = (shell: FakeShell, label: string): string[] => kids(shell, item(shell, label)).map((k) => k.tag);
const kidTexts = (shell: FakeShell, label: string): string[] => kids(shell, item(shell, label)).filter((k) => k.tag === "ui-text").map((k) => shell.textOf(k));

describe("the Review pane's rows", () => {
  it("draw the status letter as the row's decoration, its tooltip the status and the whole path, and leave the counts out while compact", async () => {
    const { shell } = await startRail(FILES);
    expect(item(shell, "a.ts").props.decoration).toEqual({ letter: "M", tone: "neutral", title: "Modified: docs/a.ts" });
    expect(item(shell, "new.ts").props.decoration).toEqual({ letter: "R", tone: "primary", title: "Renamed: docs/new.ts, was docs/old.ts" });
    // No badge, no "was …" and no count beside the name.
    expect(kidTags(shell, "new.ts")).toEqual([]);
    expect(shell.all("ui-badge")).toEqual([]);
  });

  it("say a viewed file by a named dot, not by fading the row", async () => {
    const { shell } = await startRail(FILES);
    expect(item(shell, "a.ts").props.dim).toBeUndefined();
    const dot = kids(shell, item(shell, "a.ts")).find((k) => k.tag === "ui-status-dot");
    expect(dot?.props).toEqual({ label: "Viewed", tone: "success" });
    expect(kidTags(shell, "new.ts")).not.toContain("ui-status-dot");
  });

  it("show the counts in a wider pane, with no filler and no 0, and when the pane grows", async () => {
    const wide = await startRail(FILES, { size: "regular" });
    expect(kidTexts(wide.shell, "a.ts")).toEqual(["+3"]);
    expect(kidTexts(wide.shell, "new.ts")).toEqual(["+2", "−1"]);
    const { shell } = await startRail(FILES);
    expect(kidTexts(shell, "a.ts")).toEqual([]);
    shell.initReview([], QUERY, "regular");
    await shell.settle();
    await range(shell);
    expect(kidTexts(shell, "a.ts")).toEqual(["+3"]);
  });
});

describe("the Review pane's failed reads", () => {
  it("says a linked worktree it cannot read in the list's place, as the tab does, with no spinner and no toast", async () => {
    const refused = { state: "linked-worktree", message: "C:/w/git-review is a linked worktree of C:/elsewhere" };
    const { shell } = await startRail([], {
      query: {},
      handlers: { branches: () => refused, worktrees: () => refused, "review.pulls": () => { throw new Error("git: not a repository"); } },
    });
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).toContain("This folder is a linked worktree");
    expect(shell.text()).toContain("C:/w/git-review is a linked worktree of C:/elsewhere");
    expect(shell.toasts()).toEqual([]);
  });

  it("says branches that could not be read with Retry, which lists them", async () => {
    let fail = true;
    const { shell, backend } = await startRail([], {
      query: {},
      handlers: { branches: () => { if (fail) throw new Error("plugin timed out"); return backend.branchList; } },
    });
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).toContain("Branches not loaded");
    expect(shell.toasts()).toEqual([]);
    fail = false;
    await act(shell, shell.byText("ui-button", "Retry"), "press");
    expect(shell.text()).not.toContain("Branches not loaded");
    // The list for choosing is there, its branches read.
    expect(shell.all("ui-item-list", { label: "Anything else" })).toHaveLength(1);
  });
});
