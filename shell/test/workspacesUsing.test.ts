import type { WorkspaceEntry } from "@bindings/WorkspaceEntry";
import { describe, expect, it } from "vitest";
import { workspacesUsing } from "../src/state/pluginPage";

const ws = (slug: string, ids: string[]) => ({ slug, plugins: ids.map((id) => ({ id })) }) as unknown as WorkspaceEntry;

describe("workspacesUsing", () => {
  it("lists the workspaces that have the plugin added, in list order", () => {
    const list = [ws("a", ["x"]), ws("b", ["y"]), ws("c", ["y", "x"])];
    expect(workspacesUsing(list, "x").map((w) => w.slug)).toEqual(["a", "c"]);
    expect(workspacesUsing(list, "z")).toEqual([]);
  });
});
