import { describe, expect, it, vi } from "vitest";
import { joinToFolder, menuCopyText, runMenuCopy } from "../src/state/menuCopy";

describe("a copy menu item", () => {
  it("joins a workspace path to the folder in the folder's separators", () => {
    expect(joinToFolder("C:\\projects\\papote", "src/a.rs")).toBe("C:\\projects\\papote\\src\\a.rs");
    expect(joinToFolder("C:\\projects\\papote\\", "src/a.rs")).toBe("C:\\projects\\papote\\src\\a.rs");
    expect(joinToFolder("/home/me/p", "src/a.rs")).toBe("/home/me/p/src/a.rs");
    expect(joinToFolder("/home/me/p/", "")).toBe("/home/me/p");
    expect(joinToFolder("/", "a")).toBe("/a");
  });

  it("copies the fact as it is, or the absolute path", () => {
    const ctx = { path: "src/a.rs", name: "a.rs", dir: false };
    expect(menuCopyText({ fact: "name" }, ctx, null)).toEqual({ text: "a.rs" });
    expect(menuCopyText({ fact: "path", absolute: true }, ctx, "/w")).toEqual({ text: "/w/src/a.rs" });
    expect(menuCopyText({ fact: "path", absolute: true }, ctx, null)).toHaveProperty("missing");
    expect(menuCopyText({ fact: "dir" }, ctx, "/w")).toHaveProperty("missing");
    expect(menuCopyText({ fact: "gone" }, ctx, "/w")).toHaveProperty("missing");
  });

  it("writes only with the grant, and says why not", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    expect(await runMenuCopy({ fact: "name" }, { name: "a.rs" }, null, ["clipboard.write"], { writeText })).toBeNull();
    expect(writeText).toHaveBeenCalledWith("a.rs");
    writeText.mockClear();
    expect((await runMenuCopy({ fact: "name" }, { name: "a.rs" }, null, [], { writeText }))?.code).toBe("no-permission");
    expect((await runMenuCopy({ fact: "x" }, { name: "a.rs" }, null, ["clipboard.write"], { writeText }))?.code).toBe("missing");
    expect(writeText).not.toHaveBeenCalled();
  });
});
