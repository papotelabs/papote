// Settings › Security › Approval levels, the workspace card's state (state/workspaceLevels.ts):
// when the card above saves or resets the global level shown, its baseline is read again (rows,
// states and Everything else), and no workspace change is saved until that read has answered.

import { describe, expect, it, vi } from "vitest";
import type { LevelEntry, LevelState, LevelView } from "../src/api/levelWire";
import { createWorkspaceLevelsPage, type WorkspaceLevelsDeps } from "../src/state/workspaceLevels";

function level(git: LevelState, everythingElse: LevelState, added: LevelEntry["rules"] = []): LevelView {
  return {
    level: { builtIn: true, locked: [], id: "pame", name: "Ask for shells", description: "", rules: [...added, { item: "program:git", state: git }], everythingElse },
    neverUsed: [],
  };
}

/** A read the test answers when it chooses. */
function deferred<T>() {
  let resolve: (v: T) => void = () => undefined;
  const promise = new Promise<T>((r) => { resolve = r; });
  return { promise, resolve };
}

function setup() {
  const answers: { workspace: string | undefined; answer: ReturnType<typeof deferred<LevelView>> }[] = [];
  const read = vi.fn<WorkspaceLevelsDeps["read"]>((_level, workspace) => {
    const answer = deferred<LevelView>();
    answers.push({ workspace, answer });
    return answer.promise;
  });
  const saveOverride = vi.fn<WorkspaceLevelsDeps["saveOverride"]>().mockResolvedValue({});
  const revertOverride = vi.fn<WorkspaceLevelsDeps["revertOverride"]>().mockResolvedValue({});
  const page = createWorkspaceLevelsPage("pame", { read, saveOverride, revertOverride, messageOf: String });
  /** Answers the reads asked so far: the global level, then as the workspace sees it. */
  const answer = async (global: LevelView, here: LevelView) => {
    for (const a of answers.splice(0)) a.answer.resolve(a.workspace === undefined ? global : here);
    await vi.waitFor(() => { expect(page.state.global).not.toBeNull(); });
    await Promise.resolve();
  };
  return { page, read, saveOverride, answer };
}

describe("the workspace's approval levels, after a global change", () => {
  it("reads the level shown again, and makes no change until it has answered", async () => {
    const { page, read, saveOverride, answer } = setup();
    page.open("pame", "dev");
    await answer(level("ask", "ask"), level("allow", "ask"));
    expect(page.state.change).toEqual({ level: "pame", added: [], states: [{ item: "program:git", state: "allow" }] });
    expect(read).toHaveBeenCalledTimes(2);

    // Another level was saved: the one shown stays as read.
    page.globalChanged("trust");
    expect(page.state.stale).toBe(false);
    expect(read).toHaveBeenCalledTimes(2);

    // The level shown was saved above (git now allowed, Everything else denied).
    page.globalChanged("pame");
    expect(page.state.stale).toBe(true);
    expect(read).toHaveBeenCalledTimes(4);
    expect(read.mock.calls.slice(2)).toEqual([["pame"], ["pame", "dev"]]);
    expect(await page.save({ level: "pame", added: [], states: [], everythingElse: "allow" })).toBe(false);
    expect(saveOverride).not.toHaveBeenCalled();

    await answer(level("allow", "deny"), level("allow", "allow"));
    await vi.waitFor(() => { expect(page.state.stale).toBe(false); });
    expect(page.state.global?.rules).toEqual([{ item: "program:git", state: "allow" }]);
    expect(page.state.global?.everythingElse).toBe("deny");
    // Git is no longer a change here, Everything else is.
    expect(page.state.change).toEqual({ level: "pame", added: [], states: [], everythingElse: "allow" });

    const saving = page.save({ level: "pame", added: [], states: [{ item: "program:git", state: "deny" }], everythingElse: "allow" });
    await vi.waitFor(() => { expect(saveOverride).toHaveBeenCalledTimes(1); });
    await vi.waitFor(() => { expect(read).toHaveBeenCalledTimes(6); });
    await answer(level("allow", "deny"), level("deny", "allow"));
    expect(await saving).toBe(true);
  });

  it("does nothing before a workspace is shown", () => {
    const { page, read } = setup();
    page.globalChanged("pame");
    expect(page.state.stale).toBe(false);
    expect(read).not.toHaveBeenCalled();
  });

  it("clears the wait when another workspace or level is opened", async () => {
    const { page, answer } = setup();
    page.open("pame", "dev");
    await answer(level("ask", "ask"), level("ask", "ask"));
    page.globalChanged("pame");
    expect(page.state.stale).toBe(true);
    page.open("pame", "blog");
    expect(page.state.stale).toBe(false);
    expect(page.state.global).toBeNull();
  });

  it("stays locked after a failed read, until a retry answers", async () => {
    const { page, read, saveOverride, answer } = setup();
    page.open("pame", "dev");
    await answer(level("ask", "ask"), level("ask", "ask"));
    read.mockRejectedValueOnce(new Error("offline")).mockRejectedValueOnce(new Error("offline"));
    page.globalChanged("pame");
    await vi.waitFor(() => { expect(page.state.error).toBe("Error: offline"); });
    expect(page.state.stale).toBe(true);
    expect(await page.save({ level: "pame", added: [], states: [], everythingElse: "allow" })).toBe(false);
    expect(saveOverride).not.toHaveBeenCalled();

    page.retry();
    expect(page.state.error).toBeNull();
    expect(page.state.stale).toBe(true);
    await answer(level("allow", "deny"), level("allow", "deny"));
    await vi.waitFor(() => { expect(page.state.stale).toBe(false); });
    expect(page.state.global?.everythingElse).toBe("deny");
  });

  it("does not read again before a workspace is shown", () => {
    const { page, read } = setup();
    page.retry();
    expect(read).not.toHaveBeenCalled();
  });
});
