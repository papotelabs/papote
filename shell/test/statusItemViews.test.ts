// What a status item's view gets that it lacked (Git's branch switcher): its `navigate` to a
// route (plugins/navigate.ts's routeMove, as a pane's), and its open popovers and menus closed
// when the address moves (plugins/overlays.ts).

import { describe, expect, it } from "vitest";
import { routeMove } from "../src/plugins/navigate";
import { closeOverlays, openOverlays, type OverlayHost } from "../src/plugins/overlays";
import { ViewTree } from "../src/plugins/tree";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});
const insert = (parent: string, index: number, node: unknown) => ({ op: "insert", parent, index, node });

describe("routeMove", () => {
  const HERE = "/w/dev/git/log?c=c_1&pane=git:changes";

  it("goes to the route, pushing unless replace", () => {
    expect(routeMove({ t: "navigate", route: "/w/dev/git?pane=git:changes" }, HERE)).toEqual({ to: "/w/dev/git?pane=git:changes", replace: false });
    expect(routeMove({ t: "navigate", route: "/w/dev/files", replace: true }, HERE)).toEqual({ to: "/w/dev/files", replace: true });
  });

  it("does nothing for a path or a query, which only a tab has", () => {
    expect(routeMove({ t: "navigate", path: ["a.rs"] }, HERE)).toBeNull();
    expect(routeMove({ t: "navigate", query: { line: "3" } }, HERE)).toBeNull();
    expect(routeMove({ t: "navigate", path: ["a.rs"], worktree: "fix" }, HERE)).toBeNull();
  });

  it("sets wt on the address as it stands for a worktree alone, and removes it for null", () => {
    expect(routeMove({ t: "navigate", worktree: "fix-runner" }, HERE)).toEqual({ to: "/w/dev/git/log?c=c_1&pane=git%3Achanges&wt=fix-runner", replace: false });
    expect(routeMove({ t: "navigate", worktree: null, replace: true }, `${HERE}&wt=fix-runner`)).toEqual({ to: "/w/dev/git/log?c=c_1&pane=git%3Achanges", replace: true });
  });

  it("sets wt on where a route leads", () => {
    expect(routeMove({ t: "navigate", route: "/w/dev/files?wt=old", worktree: "fix" }, HERE)).toEqual({ to: "/w/dev/files?wt=fix", replace: false });
    expect(routeMove({ t: "navigate", route: "/w/dev/files?wt=old", worktree: null }, HERE)).toEqual({ to: "/w/dev/files", replace: false });
  });
});

/** A tree with an open popover (listening to close), a closed one, an open menu (not listening) and a dialog. */
function setup() {
  const tree = new ViewTree();
  expect(tree.apply([
    insert("~", 0, el("chip", "ui-chip", { caret: true }, [], ["press"])),
    insert("~", 1, el("pop", "ui-popover", { open: true, anchor: "chip" }, [], ["close"])),
    insert("~", 2, el("shut", "ui-popover", { open: false }, [], ["close"])),
    insert("~", 3, el("menu", "ui-menu", { open: true }, [])),
    insert("~", 4, el("dlg", "ui-dialog", { open: true, title: "Sure?" }, [], ["close"])),
  ])).toEqual([]);
  const sent: { node: string; name: string; payload: unknown }[] = [];
  const host: OverlayHost = {
    tree,
    event: (node, name, payload) => { if (tree.listens(node, name)) sent.push({ node, name, payload }); },
  };
  return { tree, sent, host };
}

const openOf = (tree: ViewTree, id: string): unknown => {
  const n = tree.nodes[id];
  return n?.kind === "element" ? n.props.open : undefined;
};

describe("closing a status item's overlays when the address moves", () => {
  it("finds the open popovers and menus, not a closed one nor a dialog", () => {
    expect(openOverlays(setup().tree).sort()).toEqual(["menu", "pop"]);
  });

  it("shows them closed at once and tells a listening view why", () => {
    const t = setup();
    expect(closeOverlays(t.host, "navigate")).toBe(2);
    expect(openOf(t.tree, "pop")).toBe(false);
    expect(openOf(t.tree, "menu")).toBe(false);
    expect(openOf(t.tree, "dlg")).toBe(true);
    expect(t.sent).toEqual([{ node: "pop", name: "close", payload: { reason: "navigate" } }]);
  });

  it("does nothing when none is open", () => {
    const t = setup();
    closeOverlays(t.host, "navigate");
    t.sent.length = 0;
    expect(closeOverlays(t.host, "navigate")).toBe(0);
    expect(t.sent).toEqual([]);
  });
});
