// Delete workspace: the folder to trash is the one the dialog showed (state/workspaceMenu.ts
// `deleteChecked`), since the server trashes whatever folder the workspace has when it runs.

import type { Workspace } from "@bindings/Workspace";
import { describe, expect, it, vi } from "vitest";
import { FolderChanged, deleteChecked, deleteFailure } from "../src/state/workspaceMenu";

function ws(folder: string | null): Workspace {
  return { slug: "w", name: "W", folder } as Workspace;
}

describe("deleteChecked", () => {
  it("trashes the folder when the workspace still has the one shown", async () => {
    const remove = vi.fn(() => Promise.resolve());
    await deleteChecked(ws("/a"), true, () => Promise.resolve(ws("/a")), remove);
    expect(remove).toHaveBeenCalledWith({ workspace: "w", deleteFolder: true });
  });

  it("deletes nothing when the folder changed since it was shown", async () => {
    const remove = vi.fn(() => Promise.resolve());
    await expect(deleteChecked(ws("/a"), true, () => Promise.resolve(ws("/b")), remove)).rejects.toBeInstanceOf(FolderChanged);
    expect(remove).not.toHaveBeenCalled();
  });

  it("deletes nothing when the workspace is gone", async () => {
    const remove = vi.fn(() => Promise.resolve());
    await expect(deleteChecked(ws("/a"), true, () => Promise.resolve(null), remove)).rejects.toBeInstanceOf(FolderChanged);
    expect(remove).not.toHaveBeenCalled();
  });

  it("does not re-read when the folder stays on disk", async () => {
    const read = vi.fn(() => Promise.resolve(ws("/other")));
    const remove = vi.fn(() => Promise.resolve());
    await deleteChecked(ws("/a"), false, read, remove);
    expect(read).not.toHaveBeenCalled();
    expect(remove).toHaveBeenCalledWith({ workspace: "w" });
  });

  it("says why in the dialog's failure text", () => {
    const text = deleteFailure(new FolderChanged(), () => "", () => "other");
    expect(text).toContain("folder changed");
  });
});
