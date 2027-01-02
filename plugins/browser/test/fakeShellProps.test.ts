// The stand-in shell (test/fakeShell.ts) removes a prop set to `null`, as the shell's tree does,
// and keeps the value a later record of the same batch gives it (shell/src/plugins/tree.ts).

import { describe, expect, it } from "vitest";
import { FakeShell } from "./fakeShell.ts";

const post = (records: unknown[]) => { (globalThis as unknown as { postMessage: (m: unknown) => void }).postMessage({ t: "mutations", records }); };

describe("a prop set to null", () => {
  it("is removed, and keeps the value set after it in the same batch", () => {
    const shell = new FakeShell();
    shell.install();
    post([{ op: "insert", parent: "~", index: 0, node: { id: "n1", kind: "element", tag: "ui-text-field", props: { hint: "a", error: "b" } } }]);
    post([
      { op: "prop", id: "n1", name: "hint", value: null },
      { op: "prop", id: "n1", name: "error", value: null },
      { op: "prop", id: "n1", name: "error", value: "c" },
    ]);
    expect(shell.nodes.get("n1")?.props).toEqual({ error: "c" });
    post([{ op: "prop", id: "n1", name: "error", value: "d" }, { op: "prop", id: "n1", name: "error", value: null }]);
    expect(shell.nodes.get("n1")?.props).toEqual({});
  });
});
