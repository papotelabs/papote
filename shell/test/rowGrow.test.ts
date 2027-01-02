// @vitest-environment jsdom
// A `ui-row` with `grow` (ui/lib/layout.tsx `Row`, ui/lib/FieldNote.tsx `GROW`): inside another
// row it takes the free room; inside a row that wraps it asks for the same 14rem as a growing
// field, so it takes the next line as one block (the Browser's address field and its menu). A
// growing field inside it fills it, and does not take the outer row's wrap rule by mistake.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ViewTree, type ElementNode, type TreeNode } from "../src/plugins/tree";
import { RemoteChildren } from "../src/ui/plugins/RemoteNodes";
import type { Ctx } from "../src/ui/plugins/remoteCtx";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const el = (id: string, tag: string, props: Record<string, unknown>, children: string[] = []): ElementNode => ({ id, kind: "element", tag, props, events: [], children });

/** Draws `top` and what is under it, from `nodes`, as a view's tree would be. */
function draw(top: string, nodes: ElementNode[]): HTMLElement {
  const all: Record<string, TreeNode> = Object.fromEntries(nodes.map((n) => [n.id, n]));
  const ctx = {
    rt: { input: vi.fn(), event: vi.fn(), pick: vi.fn(), suggestions: { of: () => [], clear: vi.fn() }, tree: { listens: () => false, nodes: all } },
    headingOffset: 0,
    root: () => undefined,
    el: () => undefined,
    setEl: () => undefined,
    domId: "view-t",
    workspace: "w",
    plugin: "p",
    view: "",
  } as unknown as Ctx;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteChildren, { ids: [top], ctx }), host);
  return host;
}

const node = (host: HTMLElement, id: string): HTMLElement => {
  const found = host.querySelector<HTMLElement>(`[data-node="${id}"]`);
  if (!found) throw new Error(`no node ${id}`);
  return found;
};
const classes = (e: HTMLElement) => e.className.split(/\s+/);

/** Whether a 14rem basis applies to `e` where it stands: one of its `[selector]:basis-[14rem]` classes matches it. */
function asksForRoom(e: HTMLElement): boolean {
  return classes(e).some((c) => {
    const variant = /^\[(.+)\]:basis-\[14rem\]$/.exec(c)?.[1];
    return variant !== undefined && e.matches(variant.replaceAll("&", "*"));
  });
}

const field = el("f", "ui-text-field", { label: "Address", labelHidden: true, grow: true, value: "" });
const menu = el("m", "ui-icon-button", { icon: "ellipsis-vertical", label: "More actions" });

describe("a ui-row that grows", () => {
  it("is a prop a ui-row is accepted with", () => {
    const tree = new ViewTree();
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: { ...el("r", "ui-row", {}), children: [] } }, { op: "prop", id: "r", name: "grow", value: true }])).toEqual([]);
    expect(tree.nodes.r).toMatchObject({ props: { grow: true } });
  });

  it("asks for 14rem in a row that wraps, as a growing field does, and its field fills it without that rule", () => {
    const host = draw("o", [el("o", "ui-row", { wrap: true }, ["g"]), el("g", "ui-row", { grow: true }, ["f", "m"]), field, menu]);
    const group = node(host, "g");
    expect(classes(group)).toEqual(expect.arrayContaining(["flex-1", "min-inline-0"]));
    expect(asksForRoom(group)).toBe(true);
    const input = node(host, "f");
    expect(classes(input)).toEqual(expect.arrayContaining(["flex-1", "min-inline-0"]));
    expect(asksForRoom(input)).toBe(false);
  });

  it("takes the free room in a row that does not wrap, with no basis", () => {
    const host = draw("o", [el("o", "ui-row", {}, ["g"]), el("g", "ui-row", { grow: true }, ["f", "m"]), field, menu]);
    const group = node(host, "g");
    expect(classes(group)).toEqual(expect.arrayContaining(["flex-1", "min-inline-0"]));
    expect(asksForRoom(group)).toBe(false);
  });

  it("keeps its content's width without grow, and a growing field in a wrapping row still asks for 14rem", () => {
    const host = draw("o", [el("o", "ui-row", { wrap: true }, ["g", "f"]), el("g", "ui-row", {}, ["m"]), field, menu]);
    expect(classes(node(host, "g"))).not.toContain("flex-1");
    expect(asksForRoom(node(host, "f"))).toBe(true);
  });
});
