// One node of a view's tree, drawn by its kind. Kept apart from RemoteNodes.tsx (and free of
// DOM) so a test can drive it with a real ViewTree.

import { Match, Switch, type JSX } from "solid-js";
import type { ElementNode, TreeNode } from "../../plugins/tree";

type TextNode = Extract<TreeNode, { kind: "text" }>;

const textOf = (n: TreeNode | undefined): TextNode | null => (n?.kind === "text" ? n : null);
const elementOf = (n: TreeNode | undefined): ElementNode | null => (n?.kind === "element" ? n : null);

/**
 * Both cases are `keyed`: the part gets the node itself, the store's object for that id, which
 * stays the same while the node lives and stays readable once a `remove` takes it out of the
 * store. Unkeyed, the part would get the Match's accessor, which throws ("stale value from
 * <Match>") when read after the node left; a part reading `props.node` while it is torn down
 * (the code editor's memos and cleanups do) then broke the whole batch of records, and the
 * view stopped drawing.
 */
export function NodeSwitch(props: {
  node: TreeNode | undefined;
  text: (node: TextNode) => JSX.Element;
  element: (node: ElementNode) => JSX.Element;
}) {
  return (
    <Switch>
      <Match when={textOf(props.node)} keyed>
        {(node) => props.text(node)}
      </Match>
      <Match when={elementOf(props.node)} keyed>
        {(node) => props.element(node)}
      </Match>
    </Switch>
  );
}
