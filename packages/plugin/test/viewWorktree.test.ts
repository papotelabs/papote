import { describe, expect, it, vi } from "vitest";
import type { InitMessage } from "../src/protocol";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init: InitMessage = {
  t: "init", api: 1, slot: "shell.tab", context: { tab: "git", path: [], query: {} },
  theme: { mode: "light", tokens: {} }, locale: "en", size: "regular",
};

describe("the worktree in the view's environment", () => {
  it("is the main checkout (null) when an older shell tells none", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    shell(init);
    expect(v.environment()?.worktree).toBeNull();
  });

  it("is told at start, and again when it changes, back to the main checkout too", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const changes = vi.fn();
    v.onEnvironmentChange(changes);
    shell({ ...init, worktree: "fix-runner" });
    expect(v.environment()?.worktree).toBe("fix-runner");
    shell({ ...init, worktree: "fix-runner" });
    shell({ ...init, worktree: 3 as never });
    expect(changes).not.toHaveBeenCalled();
    shell({ ...init, worktree: null });
    shell({ ...init, worktree: "other" });
    expect(changes.mock.calls).toEqual([
      [{ size: "regular", theme: init.theme, locale: "en", worktree: null }, ["worktree"]],
      [{ size: "regular", theme: init.theme, locale: "en", worktree: "other" }, ["worktree"]],
    ]);
  });
});
