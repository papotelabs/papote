// "Ask about these lines": the prepared prompt, and which conversation it goes to (an owner that
// still exists, reopened if it ended; else a new one).

import { describe, expect, it, vi } from "vitest";
import { askAbout, ownerIds, pickOwner, promptOf, type AskDeps, type Listed } from "../src/editor/askAbout";

const lines = { path: "src/a.ts", from: 3, to: 4, text: "const a = 1;\nconst b = 2;" };

describe("promptOf", () => {
  it("names the file and lines, fences the code and leaves a blank line for the cursor", () => {
    expect(promptOf(lines)).toBe("About `src/a.ts` lines 3-4:\n```ts\nconst a = 1;\nconst b = 2;\n```\n\n");
  });
  it("says line for one line, and tags nothing for a file without extension", () => {
    expect(promptOf({ path: "Makefile", from: 5, to: 5, text: "all:" })).toBe("About `Makefile` line 5:\n```\nall:\n```\n\n");
  });
  it("fences with more backticks than the code holds", () => {
    expect(promptOf({ path: "a.md", from: 1, to: 1, text: "```js" })).toContain("````md\n```js\n````\n");
  });
});

describe("ownerIds", () => {
  it("keeps the conversation ids in order, once each", () => {
    expect(ownerIds({ owners: [{ conversation: "c_2" }, { conversation: "c_1" }, { conversation: "c_2" }, { nope: 1 }] })).toEqual(["c_2", "c_1"]);
  });
  it("reads nothing from another shape", () => {
    expect(ownerIds(null)).toEqual([]);
    expect(ownerIds({ owners: "c_1" })).toEqual([]);
  });
});

function deps(listed: Record<string, Listed>, owners: unknown = { owners: [] }, extra: Partial<AskDeps> = {}) {
  const drafts: Record<string, string> = {};
  const d: AskDeps = {
    owners: vi.fn(() => Promise.resolve(owners)),
    listed: (id) => listed[id],
    reopen: vi.fn(() => Promise.resolve()),
    create: vi.fn(() => Promise.resolve("c_new")),
    draftOf: (id) => drafts[id] ?? "",
    setDraft: (id, text) => { drafts[id] = text; },
    open: vi.fn(),
    ...extra,
  };
  return { d, drafts };
}

const here = (state: Listed["state"]): Listed => ({ workspace: "ws", state });

describe("pickOwner", () => {
  it("takes the first owner that still exists", async () => {
    const { d } = deps({ c_2: here("your-turn") });
    expect(await pickOwner(["c_9", "c_2"], "ws", d)).toBe("c_2");
  });
  it("passes over one of another workspace, and answers null when none is left", async () => {
    const { d } = deps({ c_1: { workspace: "other", state: "your-turn" } });
    expect(await pickOwner(["c_1", "c_9"], "ws", d)).toBeNull();
  });
  it("reopens an ended one, and passes over one that cannot be reopened", async () => {
    const { d } = deps({ c_1: here("ended"), c_2: here("done") }, undefined, { reopen: vi.fn((id: string) => (id === "c_1" ? Promise.reject(new Error("no")) : Promise.resolve())) });
    expect(await pickOwner(["c_1", "c_2"], "ws", d)).toBe("c_2");
    expect(d.reopen).toHaveBeenCalledTimes(2);
  });
});

describe("askAbout", () => {
  it("asks the owners about the lines, with the folder only in a worktree", async () => {
    const { d } = deps({});
    await askAbout(lines, "ws", "wt-1", d);
    expect(d.owners).toHaveBeenCalledWith({ path: "src/a.ts", start: 3, end: 4, folder: "wt-1" });
    await askAbout(lines, "ws", null, d);
    expect(d.owners).toHaveBeenLastCalledWith({ path: "src/a.ts", start: 3, end: 4 });
  });
  it("puts the prompt, unsent, in the existing owner's composer and opens it", async () => {
    const { d, drafts } = deps({ c_1: here("your-turn") }, { owners: [{ conversation: "c_gone" }, { conversation: "c_1" }] });
    expect(await askAbout(lines, "ws", null, d)).toEqual({ conversation: "c_1", created: false });
    expect(drafts.c_1).toBe(promptOf(lines));
    expect(d.create).not.toHaveBeenCalled();
    expect(d.open).toHaveBeenCalledWith("c_1", "ws");
  });
  it("keeps what was already typed there", async () => {
    const { d, drafts } = deps({ c_1: here("your-turn") }, { owners: [{ conversation: "c_1" }] });
    d.setDraft("c_1", "Why?\n");
    await askAbout(lines, "ws", null, d);
    expect(drafts.c_1).toBe(`Why?\n\n${promptOf(lines)}`);
  });
  it("creates a conversation with the prompt as a draft when no owner exists", async () => {
    const { d, drafts } = deps({}, { owners: [{ conversation: "c_gone" }] });
    expect(await askAbout(lines, "ws", null, d)).toEqual({ conversation: "c_new", created: true });
    expect(drafts.c_new).toBe(promptOf(lines));
    expect(d.open).toHaveBeenCalledWith("c_new", "ws");
  });
  it("creates one too when there is no answer (no Git plugin)", async () => {
    const { d } = deps({}, undefined, { owners: vi.fn(() => Promise.reject(new Error("no plugin"))) });
    expect((await askAbout(lines, "ws", null, d)).created).toBe(true);
  });
});
