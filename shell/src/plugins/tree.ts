// The receiver: a view's tree as a Solid store, changed by the worker's mutation records.
// Nodes are kept flat by id, so a `text` or `prop` record sets one path and only what reads it
// is drawn again (wiki: Remote rendering, "a mutation sets one signal or inserts one node").
// Text fields are the shell's: what the person types is written here at once, and a value from
// the worker for an older input is dropped.

import { batch } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { SHARED_PROPS, componentSpec, sharedPropFault, takesProp } from "./components";
import { MAX_DEPTH, ROOT_ID, parseRecord, type MutationRecord, type RefusalCode, type WireNode } from "./protocol";

export type TreeNode =
  | { id: string; kind: "text"; data: string }
  | { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: string[] };

export type ElementNode = Extract<TreeNode, { kind: "element" }>;

export interface Refusal {
  code: RefusalCode;
  node: string | null;
  message: string;
}

/** A tree holds at most this many nodes; inserts beyond are refused. */
export const MAX_NODES = 20_000;

export class ViewTree {
  readonly nodes: Record<string, TreeNode | undefined>;
  private readonly set: (fn: (nodes: Record<string, TreeNode | undefined>) => void) => void;
  private count = 0;
  /** Per text field: the seq of the person's latest input. */
  private readonly inputSeq = new Map<string, number>();
  /** Per list: the seq of the person's latest change of its selection. */
  private readonly selectSeq = new Map<string, number>();
  /**
   * Per node: its depth, the root's children at 0. Kept so the depth cap holds for the whole
   * tree: a view inserting one node at a time under the last could otherwise nest without end,
   * and removing that chain would overflow the stack.
   */
  private readonly depth = new Map<string, number>();
  /** Per node whose spec has a `nest` cap, when it stands in its own tag: how many of it are above it. */
  private readonly nested = new Map<string, number>();

  constructor() {
    const root: TreeNode = { id: ROOT_ID, kind: "element", tag: "ui-root", props: {}, events: [], children: [] };
    const [nodes, setNodes] = createStore<Record<string, TreeNode | undefined>>({ [ROOT_ID]: root });
    this.nodes = nodes;
    this.set = (fn) => { setNodes(produce(fn)); };
  }

  /** The root's children: what the view has drawn so far. */
  get rootChildren(): readonly string[] {
    const root = this.nodes[ROOT_ID];
    return root?.kind === "element" ? root.children : [];
  }

  /**
   * Applies one `mutations` batch in one store update. A record that does not fit is refused
   * and the rest applied; the refusals go back to the worker as `error` messages.
   */
  apply(records: readonly unknown[]): Refusal[] {
    const refusals: Refusal[] = [];
    batch(() => {
      this.set((nodes) => {
        for (const raw of records) {
          const record = parseRecord(raw);
          const refusal = record ? this.applyOne(nodes, record) : { code: "bad-record" as const, node: null, message: "Not a mutation record." };
          if (refusal) refusals.push(refusal);
        }
      });
    });
    return refusals;
  }

  /** The person typed in a text field: shown at once; returns the input's seq. */
  input(id: string, value: string): number {
    const seq = (this.inputSeq.get(id) ?? 0) + 1;
    this.inputSeq.set(id, seq);
    this.set((nodes) => {
      const node = nodes[id];
      if (node?.kind === "element") node.props.value = value;
    });
    return seq;
  }

  /** The seq of the person's latest input in text field `id`; 0 before any. */
  inputSeqOf(id: string): number {
    return this.inputSeq.get(id) ?? 0;
  }

  /**
   * The person changed a list's selection: shown at once; returns the change's seq, which the
   * `select` event carries. A `selected` from the worker with an older seq is dropped.
   */
  select(id: string, keys: readonly string[]): number {
    const seq = (this.selectSeq.get(id) ?? 0) + 1;
    this.selectSeq.set(id, seq);
    this.local(id, "selected", [...keys]);
    return seq;
  }

  /**
   * The shell changed what it shows at once, before the view hears of it: a choice in a select,
   * a box checked, the current tab, an overlay closed. The view may set the prop back.
   */
  local(id: string, name: string, value: unknown): void {
    this.set((nodes) => {
      const node = nodes[id];
      if (node?.kind === "element" && node.tag !== "ui-root") node.props[name] = value;
    });
  }

  /** The element the worker may hear `name` from: it exists and listens to it. */
  listens(id: string, name: string): boolean {
    const node = this.nodes[id];
    return node?.kind === "element" && node.events.includes(name);
  }

  private applyOne(nodes: Record<string, TreeNode | undefined>, record: MutationRecord): Refusal | null {
    switch (record.op) {
      case "insert":
        return this.applyInsert(nodes, record);
      case "remove":
        return this.applyRemove(nodes, record);
      case "text": {
        const node = nodes[record.id];
        if (node?.kind !== "text") return bad("bad-node", record.id, `No text node ${record.id}.`);
        node.data = record.data;
        return null;
      }
      case "prop":
        return this.applyProp(nodes, record);
    }
  }

  private applyInsert(nodes: Record<string, TreeNode | undefined>, record: Extract<MutationRecord, { op: "insert" }>): Refusal | null {
    const parent = nodes[record.parent];
    if (parent?.kind !== "element") return bad("bad-node", record.parent, `No element ${record.parent}.`);
    if (parent.tag !== "ui-root" && !componentSpec(parent.tag)?.children) {
      return bad("bad-node", record.parent, `${parent.tag} holds no children.`);
    }
    if (record.index > parent.children.length) return bad("bad-node", record.parent, `No index ${record.index}.`);
    // The children's tags are read only for a parent that caps some: a list built row by row stays linear.
    if (componentSpec(parent.tag)?.most) {
      const held = parent.children.map((c) => { const n = nodes[c]; return n?.kind === "element" ? n.tag : ""; });
      const over = tooMany(parent.tag, [...held, record.node.kind === "element" ? record.node.tag : ""]);
      if (over !== null) return bad("bad-node", record.node.id, over);
    }
    const flat: Flat[] = [];
    const top = record.parent === ROOT_ID ? 0 : (this.depth.get(record.parent) ?? 0) + 1;
    const refusal = this.check(nodes, record.node, parent.tag, top, flat, new Set(), this.nested.get(record.parent) ?? 0);
    if (refusal) return refusal;
    if (this.count + flat.length > MAX_NODES) return bad("bad-node", record.node.id, "The view has too many nodes.");
    for (const [node, depth, nest] of flat) {
      nodes[node.id] = node;
      this.depth.set(node.id, depth);
      if (nest > 0) this.nested.set(node.id, nest);
    }
    this.count += flat.length;
    parent.children.splice(record.index, 0, record.node.id);
    return null;
  }

  private applyRemove(nodes: Record<string, TreeNode | undefined>, record: Extract<MutationRecord, { op: "remove" }>): Refusal | null {
    const parent = nodes[record.parent];
    if (parent?.kind !== "element") return bad("bad-node", record.parent, `No element ${record.parent}.`);
    const id = parent.children[record.index];
    if (id === undefined) return bad("bad-node", record.parent, `No child ${record.index}.`);
    parent.children.splice(record.index, 1);
    this.drop(nodes, id);
    return null;
  }

  private applyProp(nodes: Record<string, TreeNode | undefined>, record: Extract<MutationRecord, { op: "prop" }>): Refusal | null {
    const node = nodes[record.id];
    if (node?.kind !== "element" || node.tag === "ui-root") return bad("bad-node", record.id, `No element ${record.id}.`);
    const spec = componentSpec(node.tag);
    if (!spec || !takesProp(spec, record.name)) {
      return bad("bad-prop", record.id, `${node.tag} has no prop ${record.name}.`);
    }
    const fault = sharedPropFault(spec, record.name, record.value);
    if (fault !== null) return bad("bad-prop", record.id, `${node.tag}: ${fault}`);
    // The shell owns a field's value: one meant for an older input than the latest is dropped.
    // The SDK stamps a value the view sets on its own with the latest input it has had, so it
    // is shown unless the person typed since (wiki: Remote rendering, "Virtual lists").
    if (record.name === "value" && (record.seq ?? 0) < (this.inputSeq.get(record.id) ?? 0)) return null;
    // And a list's selection: one meant for an older change than the latest is dropped.
    if (record.name === "selected" && (record.seq ?? 0) < (this.selectSeq.get(record.id) ?? 0)) return null;
    // Removed in place, so only what reads this prop is told, not every reader of `props`.
    if (record.value === null) Reflect.deleteProperty(node.props, record.name);
    else node.props[record.name] = record.value;
    return null;
  }

  /**
   * Checks a subtree before any of it is inserted, flattening it into `out`. `parentNest`: how
   * many of its own tag the parent stands in (its `nested`), for a spec's `nest`.
   */
  private check(
    nodes: Record<string, TreeNode | undefined>,
    node: WireNode,
    parentTag: string,
    depth: number,
    out: Flat[],
    seen: Set<string>,
    parentNest: number,
  ): Refusal | null {
    if (nodes[node.id] !== undefined || seen.has(node.id)) return bad("bad-node", node.id, `The id ${node.id} is taken.`);
    if (depth > MAX_DEPTH) return bad("bad-node", node.id, `The view nests deeper than ${MAX_DEPTH}.`);
    seen.add(node.id);
    const only = componentSpec(parentTag)?.only;
    if (only && (node.kind === "text" || !only.includes(node.tag))) {
      return bad("bad-node", node.id, `${parentTag} holds only ${only.join(", ")}.`);
    }
    if (node.kind === "text") {
      out.push([{ id: node.id, kind: "text", data: node.data }, depth, 0]);
      return null;
    }
    const spec = componentSpec(node.tag);
    if (!spec) return bad("bad-tag", node.id, `No component ${node.tag}.`);
    if (spec.within && !spec.within.includes(parentTag)) return bad("bad-node", node.id, `${node.tag} goes only in ${spec.within.join(", ")}.`);
    const faulty = elementFault(spec, node);
    if (faulty) return faulty;
    // A submenu item in a submenu item: as many of its own tag above it as its spec allows.
    const nest = spec.nest !== undefined && parentTag === node.tag ? parentNest + 1 : 0;
    const tooDeep = nestFault(spec.nest, nest, node);
    if (tooDeep) return tooDeep;
    out.push([{
      id: node.id,
      kind: "element",
      tag: node.tag,
      props: node.props,
      events: node.events.filter((e) => spec.events.includes(e)),
      children: node.children.map((c) => c.id),
    }, depth, nest]);
    for (const child of node.children) {
      const refusal = this.check(nodes, child, node.tag, depth + 1, out, seen, nest);
      if (refusal) return refusal;
    }
    return null;
  }

  private drop(nodes: Record<string, TreeNode | undefined>, id: string): void {
    const node = nodes[id];
    if (!node) return;
    if (node.kind === "element") for (const child of node.children) this.drop(nodes, child);
    // Deleting the key (not setting undefined) keeps the store small.
    Reflect.deleteProperty(nodes, id);
    this.inputSeq.delete(id);
    this.selectSeq.delete(id);
    this.depth.delete(id);
    this.nested.delete(id);
    this.count -= 1;
  }
}

/** A node checked for insert: the node, its depth, and how many of its own tag it stands in. */
type Flat = [TreeNode, number, number];

function bad(code: RefusalCode, node: string | null, message: string): Refusal {
  return { code, node, message };
}

/** The refusal of an element nested deeper in itself than its spec's `nest` allows, or null when it is not. */
function nestFault(limit: number | undefined, nest: number, node: Extract<WireNode, { kind: "element" }>): Refusal | null {
  if (limit === undefined || nest <= limit) return null;
  return bad("bad-node", node.id, `${node.tag} nests at most ${String(limit)} deep in itself.`);
}

/** What is wrong with an element's props and children against its spec, or null when nothing is. */
function elementFault(spec: NonNullable<ReturnType<typeof componentSpec>>, node: Extract<WireNode, { kind: "element" }>): Refusal | null {
  const unknown = Object.keys(node.props).find((p) => !takesProp(spec, p));
  if (unknown !== undefined) return bad("bad-prop", node.id, `${node.tag} has no prop ${unknown}.`);
  for (const name of SHARED_PROPS) {
    const fault = sharedPropFault(spec, name, node.props[name]);
    if (fault !== null) return bad("bad-prop", node.id, `${node.tag}: ${fault}`);
  }
  if (!spec.children && node.children.length > 0) return bad("bad-node", node.id, `${node.tag} holds no children.`);
  const over = tooMany(node.tag, node.children.map((c) => (c.kind === "element" ? c.tag : "")));
  if (over !== null) return bad("bad-node", node.id, over);
  return null;
}

/** Why a `parentTag` holding children of these tags breaks its spec's `most`, or null when it does not. */
function tooMany(parentTag: string, tags: readonly string[]): string | null {
  const most = componentSpec(parentTag)?.most;
  if (!most) return null;
  for (const [tag, cap] of Object.entries(most)) {
    if (tags.filter((t) => t === tag).length > cap) return `${parentTag} holds at most ${String(cap)} ${tag}.`;
  }
  return null;
}
