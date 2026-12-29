// The workspace symbols the view keeps (views/symbolsModel.ts): Files' `symbols.search` answer read.

import { describe, expect, it } from "vitest";
import { readWorkspaceSymbols } from "../views/symbolsModel.ts";

describe("readWorkspaceSymbols", () => {
  it("reads the items, dropping what is not a symbol", () => {
    const items = [
      { name: "parse", kind: "function", path: "src/a.ts", line: 12, col: 4, container: "Parser" },
      { name: "x", kind: "variable", path: "b.ts", line: 1 },
      { name: "", kind: "function", path: "a.ts", line: 1 },
      { name: "bad", kind: "weird", path: "a.ts", line: 1 },
      { name: "line", kind: "class", path: "a.ts", line: 0 },
      { name: "nopath", kind: "class", line: 1 },
      "x",
    ];
    expect(readWorkspaceSymbols({ items })).toEqual([
      { name: "parse", kind: "function", path: "src/a.ts", line: 12, col: 4, container: "Parser" },
      { name: "x", kind: "variable", path: "b.ts", line: 1 },
    ]);
  });

  it("is null for an answer that is not { items }", () => {
    expect(readWorkspaceSymbols(null)).toBeNull();
    expect(readWorkspaceSymbols({ items: 3 })).toBeNull();
    expect(readWorkspaceSymbols({ items: [], errors: [1] })).toEqual([]);
  });
});
