// The Risk sizes table's pure part: grouping by kind, how a row stands against Papote's, and the
// table with one row set, added, removed or put back, and the added plugins' tools a row may size.

import { describe, expect, it } from "vitest";
import type { SizeRow } from "../src/api/levelWire";
import { groupRows, loweredFrom, readPluginTools, resetSize, rowState, withSize, withoutSize } from "../src/state/riskSizes";

const shipped: SizeRow[] = [
  { item: "program:bash", size: "large" },
  { item: "program:docker", size: "large" },
  { item: "network:*", size: "large" },
];

describe("grouping", () => {
  it("groups by kind in the page's order and leaves out a kind with no row", () => {
    const rows: SizeRow[] = [...shipped, { item: "files.write:${workspace}/**", size: "medium" }, { item: "secret:git/token", size: "large" }];
    expect(groupRows(rows).map((g) => g.kind)).toEqual(["program", "files.write", "network", "secret"]);
    expect(groupRows(rows)[0]?.rows.map((r) => r.item)).toEqual(["program:bash", "program:docker"]);
    expect(groupRows([])).toEqual([]);
  });
});

describe("a row against Papote's", () => {
  it("is shipped, changed or the person's own", () => {
    expect(rowState(shipped, { item: "program:bash", size: "large" })).toBe("shipped");
    expect(rowState(shipped, { item: "program:bash", size: "medium" })).toBe("changed");
    expect(rowState(shipped, { item: "program:git", size: "large" })).toBe("added");
  });

  it("says what Papote rates a row that was lowered, and nothing when it was raised or is new", () => {
    expect(loweredFrom(shipped, { item: "program:bash", size: "medium" })).toBe("large");
    expect(loweredFrom(shipped, { item: "program:bash", size: "large" })).toBeNull();
    expect(loweredFrom(shipped, { item: "program:git", size: "small" })).toBeNull();
  });
});

describe("editing", () => {
  it("sets a row, adds one that is not there, removes one and puts one back", () => {
    expect(withSize(shipped, "program:bash", "small")[0]).toEqual({ item: "program:bash", size: "small" });
    expect(withSize(shipped, "program:git", "medium").at(-1)).toEqual({ item: "program:git", size: "medium" });
    expect(withoutSize(shipped, "program:docker").map((r) => r.item)).toEqual(["program:bash", "network:*"]);
    const lowered = withSize(shipped, "program:bash", "small");
    expect(resetSize(lowered, shipped, "program:bash")).toEqual(shipped);
    const added = withSize(shipped, "program:git", "medium");
    expect(resetSize(added, shipped, "program:git")).toEqual(shipped);
  });
});

describe("the plugins' tools", () => {
  it("lists each plugin's tools in order and names the plugins whose tools could not be read", async () => {
    const read = await readPluginTools(
      [{ id: "git", name: "Git" }, { id: "docker", name: "Docker" }, { id: "notes", name: "Notes" }],
      (plugin) => (plugin === "docker" ? Promise.reject(new Error("gone")) : Promise.resolve(plugin === "git" ? [{ name: "push", size: "large" as const }] : undefined)),
    );
    expect(read.tools).toEqual([{ plugin: "git", pluginName: "Git", tool: "push", size: "large" }]);
    expect(read.failed).toEqual(["Docker"]);
    expect(groupRows([{ item: "tool:git.push", size: "large" }, { item: "agent.call:*", size: "medium" }, { item: "capability:terminal", size: "large" }]).map((g) => g.kind)).toEqual(["capability", "tool", "agent.call"]);
  });
});
