// The Changes tree reads its kept Compact folders choice when the pane starts, not when the list is made
// (views/changeList.ts `start`, views/pane.ts).

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { FakeShell, preload } from "./fakeShell.ts";

await preload(() => import("../views/pane.ts"));

let shell: FakeShell;

async function start(kept: unknown): Promise<number> {
  const backend = new FakeBackend();
  backend.changes = ok({ conflicts: [], staged: [], unstaged: [{ path: "a/b/x.ts", letter: "M" }], untracked: [] });
  shell = new FakeShell(backend.handlers());
  if (kept !== undefined) shell.state.set("changes.compactFolders", kept);
  shell.install();
  vi.resetModules();
  await import("../views/pane.ts");
  shell.initPane();
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return shell.one("ui-tree").props.count as number;
}

afterEach(() => {
  shell.post({ t: "dispose" });
});

describe("the kept Compact folders choice", () => {
  it("shows a chain of folders as one row by default", async () => {
    expect(await start(undefined)).toBe(3);
  });

  it("shows every folder when the person turned compacting off", async () => {
    expect(await start(false)).toBe(4);
  });

  it("ignores a kept value that is not a boolean", async () => {
    expect(await start("no")).toBe(3);
  });
});
