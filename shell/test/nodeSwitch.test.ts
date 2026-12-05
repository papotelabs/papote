import { createComponent, createMemo, createRoot, onCleanup, type JSX } from "solid-js";
import { describe, expect, it } from "vitest";
import { ROOT_ID } from "../src/plugins/protocol";
import { ViewTree, type ElementNode } from "../src/plugins/tree";
import { NodeSwitch } from "../src/ui/plugins/NodeSwitch";

const editor = (id: string, doc: string) => ({
  op: "insert",
  parent: ROOT_ID,
  index: 0,
  node: { id, kind: "element", tag: "ui-code-editor", props: { doc }, events: [], children: [] },
});

/** A part that reads its node in a memo and while it is torn down, as the code editor does. */
function readingPart(seen: string[]) {
  return (props: { node: ElementNode }): JSX.Element => {
    const doc = createMemo(() => String(props.node.props.doc));
    onCleanup(() => { seen.push(`${props.node.id}:${doc()}:${String(props.node.props.doc)}`); });
    return doc as unknown as JSX.Element; // drawn as a function, as Solid draws a reactive child
  };
}

/** Draws node `id` of `tree` with NodeSwitch, the way RemoteNodes does, and reads what it draws. */
function draw(tree: ViewTree, id: string, seen: string[]): { drawn: () => unknown; dispose: () => void } {
  const Part = readingPart(seen);
  return createRoot((dispose) => {
    const out = createComponent(NodeSwitch, {
      get node() { return tree.nodes[id]; },
      text: (node) => node.data,
      element: (node) => createComponent(Part, { node }),
    });
    const drawn = createMemo(() => {
      let value: unknown = out;
      while (typeof value === "function") value = (value as () => unknown)();
      return value;
    });
    return { drawn, dispose };
  });
}

describe("NodeSwitch", () => {
  it("lets a part read its node while a remove tears it down", () => {
    const tree = new ViewTree();
    expect(tree.apply([editor("n1", "a.txt")])).toEqual([]);
    const seen: string[] = [];
    const { drawn, dispose } = draw(tree, "n1", seen);
    expect(drawn()).toBe("a.txt");

    // The Files pane swaps its editor for a spinner: the editor's node leaves the store.
    expect(() => tree.apply([{ op: "remove", parent: ROOT_ID, index: 0 }])).not.toThrow();
    expect(seen).toEqual(["n1:a.txt:a.txt"]);
    expect(drawn()).toBeUndefined();
    dispose();
  });

  it("keeps the part while only a prop changes", () => {
    const tree = new ViewTree();
    tree.apply([editor("n1", "a.txt")]);
    const seen: string[] = [];
    const { drawn, dispose } = draw(tree, "n1", seen);
    tree.apply([{ op: "prop", id: "n1", name: "doc", value: "b.txt" }]);
    expect(drawn()).toBe("b.txt");
    expect(seen).toEqual([]);
    dispose();
    expect(seen).toEqual(["n1:b.txt:b.txt"]);
  });
});
