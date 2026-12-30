// What the shell refuses of a view's tree, checked in the tests as the shell checks it
// (`componentSpec` of @papote/plugin): an unknown tag, a prop the tag does not take, children in a
// tag that holds none, a child the tag's `only` leaves out, a node outside the tags its `within`
// names, more children of a tag than its `most`. The shell drops what it refuses without a console
// error, so a view that sends it passes every other test while the person sees nothing.

import { componentSpec, takesProp } from "@papote/plugin";
import type { Node } from "./fakeShell.ts";

/** Why the shell refuses the tree under `root`, one line a fault; empty when it takes it all. */
export function specFaults(nodes: ReadonlyMap<string, Node>, root = "~"): string[] {
  const faults: string[] = [];
  const visit = (node: Node, parent: Node | null): void => {
    if (node.kind === "text") return;
    const kids = node.children.map((id) => nodes.get(id)).filter((n): n is Node => n !== undefined);
    const spec = componentSpec(node.tag);
    if (node.tag === "ui-root") {
      for (const k of kids) visit(k, node);
      return;
    }
    if (spec === undefined) {
      faults.push(`${node.tag} is no component`);
      return;
    }
    for (const name of Object.keys(node.props)) if (!takesProp(spec, name)) faults.push(`${node.tag} takes no prop ${name}`);
    if (!spec.children && kids.length > 0) faults.push(`${node.tag} holds no children`);
    if (spec.within !== undefined && (parent === null || !spec.within.includes(parent.tag))) faults.push(`${node.tag} stands only in ${spec.within.join(", ")}, not in ${parent?.tag ?? "nothing"}`);
    const only = spec.only;
    if (only !== undefined) for (const k of kids) if (k.kind === "text" || !only.includes(k.tag)) faults.push(`${node.tag} holds no ${k.kind === "text" ? "text" : k.tag}`);
    for (const [tag, most] of Object.entries(spec.most ?? {})) {
      const count = kids.filter((k) => k.tag === tag).length;
      if (count > most) faults.push(`${node.tag} holds ${count} ${tag}, at most ${most}`);
    }
    for (const k of kids) visit(k, node);
  };
  const start = nodes.get(root);
  if (start !== undefined) visit(start, null);
  return faults;
}
