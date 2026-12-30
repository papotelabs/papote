// A panel's head (views/frame.ts): the title, the lending plugin's chip, then the panel's icon
// buttons, on one line at every width: the title is cut, the buttons keep their width, and the ⋯
// (the only way to the panel's size, place and Remove menu) is never pushed off the frame. The
// head is kept across updates, as the keyboard's focus on its title or its ⋯ needs.

import { describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

let shell: FakeShell;

async function start(b: FakeBackend): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function panel(id: string, plugin: string, kind: string, title: string, width: number, config: Record<string, unknown> = {}): PanelData {
  return { id, plugin, panel: kind, title, width, height: "fit", column: 1, row: 1, config };
}

const dash = (panels: PanelData[]): DashboardData => ({ id: "d_1", name: "Today", icon: "kanban", panels });
const kids = (n: Node): Node[] => n.children.map((id) => shell.nodes.get(id) as Node);

/** The head of the frame named `label`: its row, the title and the buttons' row. */
function headOf(label: string): { head: Node; title: Node; actions: Node } {
  const [head] = kids(shell.one("ui-panel", { label }));
  const all = kids(head as Node);
  return { head: head as Node, title: all[0] as Node, actions: all.at(-1) as Node };
}

describe("a panel's head", () => {
  it("stays on one line in a Note one column wide: the title, then icon buttons only, the ⋯ last", async () => {
    await start(new FakeBackend([dash([panel("p_n", "dashboard", "note", "Note", 1, { text: "Hi" })])]));
    const { head, title, actions } = headOf("Note");
    expect(head.props).toMatchObject({ justify: "between", align: "center" });
    expect(kids(head)).toHaveLength(2);
    expect([title.tag, shell.textOf(title)]).toEqual(["ui-heading", "Note"]);
    const [own, menu] = kids(actions);
    // No row of the head wraps: the shell cuts the title, and the buttons keep their width.
    expect([head, actions, own].map((n) => n?.props.wrap)).toEqual([undefined, undefined, undefined]);
    expect(kids(own as Node).map((b) => [b.tag, b.props.icon, b.props.label])).toEqual([["ui-icon-button", "pencil", "Edit text of Note"]]);
    expect([menu?.tag, menu?.props.icon, menu?.props.label]).toEqual(["ui-icon-button", "ellipsis", "Actions for Note"]);
    expect(kids(actions)).toHaveLength(2);
  });

  it("names a lent panel's plugin in a chip, but not one column wide nor when it repeats the title: the menu says it then", async () => {
    const lent = (id: string, title: string, width: number, row: number) => ({ ...panel(id, "runner", "runs", title, width), row });
    const b = new FakeBackend([dash([lent("p_r", "Runs of the release pipeline", 2, 1), lent("p_1", "Narrow", 1, 2), lent("p_2", "runner ", 2, 3)])]);
    b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    const tags = (label: string) => kids(headOf(label).head).map((n) => (n.tag === "ui-badge" ? shell.textOf(n) : n.tag));
    expect(tags("Runs of the release pipeline, lent by Runner")).toEqual(["ui-heading", "Runner", "ui-row"]);
    expect(tags("Narrow, lent by Runner")).toEqual(["ui-heading", "ui-row"]);
    expect(tags("runner , lent by Runner")).toEqual(["ui-heading", "ui-row"]);
    shell.event(shell.one("ui-icon-button", { label: "Actions for Narrow" }), "press");
    await shell.settle();
    expect(kids(shell.one("ui-menu", { open: true }))[0]).toMatchObject({ tag: "ui-menu-heading", props: { label: "From Runner" } });
    // Another plugin's panel may be one row high.
    expect(shell.all("ui-menu-item", { label: "1 row" })).toHaveLength(1);
    // Widened, the narrow one shows its chip, between the title and the buttons.
    b.dashboards[0] = dash((b.dashboards[0]?.panels ?? []).map((p) => (p.id === "p_1" ? { ...p, width: 2 } : p)));
    b.version += 1;
    shell.viewEvent("changed", { version: b.v });
    await shell.settle();
    expect(tags("Narrow, lent by Runner")).toEqual(["ui-heading", "Runner", "ui-row"]);
    expect(shell.refused).toEqual([]);
  });

  it("puts a lent panel's headings under its h3 title: the slot shifts them by 2", async () => {
    const b = new FakeBackend([dash([panel("p_r", "runner", "runs", "Runs", 2)])]);
    b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    const { title } = headOf("Runs, lent by Runner");
    expect(title.props.level).toBe(3);
    // The lent view's level 2 (a heading, a `ui-empty` or `ui-error-state` title) is then an h4.
    expect(shell.one("ui-slot").props.headingOffset).toBe(2);
  });

  it("is kept, with its title's handle, its pencil and its ⋯, when the panel is widened and renamed", async () => {
    const note = panel("p_n", "dashboard", "note", "Note", 1, { text: "Hi" });
    const b = new FakeBackend([dash([note])]);
    await start(b);
    const before = headOf("Note");
    const handle = shell.one("ui-grid-handle");
    const pencil = shell.one("ui-icon-button", { icon: "pencil" });
    const drawn = shell.records.length;

    b.dashboards[0] = dash([{ ...note, width: 4, title: "Plan" }]);
    b.version += 1;
    shell.viewEvent("changed", { version: b.v });
    await shell.settle();
    expect(shell.refused).toEqual([]);

    const after = headOf("Plan");
    expect([after.head.id, after.title.id, after.actions.id]).toEqual([before.head.id, before.title.id, before.actions.id]);
    expect(shell.one("ui-grid-handle").id).toBe(handle.id);
    expect(shell.one("ui-icon-button", { icon: "pencil" })).toMatchObject({ id: pencil.id, props: { label: "Edit text of Plan" } });
    expect(shell.one("ui-icon-button", { icon: "ellipsis" }).props.label).toBe("Actions for Plan");
    expect(shell.one("ui-grid-cell", { key: "p_n" }).props).toMatchObject({ columns: 4, label: "Plan" });
    // Nothing of the head's rows was taken out or put in: the wide panel has the nodes the narrow one had.
    const rows = new Set([after.head.id, after.title.id, after.actions.id]);
    expect(shell.records.slice(drawn).filter((r) => (r.op === "insert" || r.op === "remove") && rows.has(r.parent))).toEqual([]);
    expect(after.head.props.wrap).toBeUndefined();
  });
});
