// A panel's head (views/frame.ts): the title with the lending plugin's badge, then the panel's
// buttons, in rows that wrap. In a panel one column wide the buttons go under the title instead of
// past the frame's edge, where the pencil (the only way to the panel's size, place and Remove menu)
// was cut. The head is kept across updates, as the keyboard's focus on its title or pencil needs.

import { describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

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

/** The head of the frame named `label`: its row, the title's row and the buttons' row. */
function headOf(label: string): { head: Node; title: Node; actions: Node } {
  const [head] = kids(shell.one("ui-panel", { label }));
  const [title, actions] = kids(head as Node);
  return { head: head as Node, title: title as Node, actions: actions as Node };
}

describe("a panel's head", () => {
  it("wraps in a Note one column wide: the title first, then its buttons and the pencil, at the end", async () => {
    await start(new FakeBackend([dash([panel("p_n", "dashboard", "note", "Note", 1, { text: "Hi" })])]));
    const { head, title, actions } = headOf("Note");
    expect(head.props).toMatchObject({ justify: "between", align: "center", wrap: true });
    expect(kids(head)).toHaveLength(2);
    expect(title.props.wrap).toBe(true);
    expect(shell.textOf(title)).toBe("Note");
    // The buttons are one item of the head: they leave the title's line together, and stay at the end.
    expect(actions.props).toMatchObject({ justify: "end", wrap: true });
    const [own, pencil] = kids(actions);
    expect(own?.props).toMatchObject({ justify: "end", wrap: true });
    expect(kids(own as Node).map((b) => shell.textOf(b))).toEqual(["Edit text", "Automate…"]);
    expect([pencil?.tag, pencil?.props.label]).toEqual(["ui-icon-button", "Edit Note: size, place, removal"]);
    expect(kids(actions)).toHaveLength(2);
  });

  it("keeps a lent panel's title and its plugin's badge together, before the pencil", async () => {
    const b = new FakeBackend([dash([panel("p_r", "runner", "runs", "Runs of the release pipeline", 1)])]);
    b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    const { head, title, actions } = headOf("Runs of the release pipeline, lent by Runner");
    expect(head.props.wrap).toBe(true);
    expect(title.props.wrap).toBe(true);
    expect(kids(title).map((n) => [n.tag, shell.textOf(n)])).toEqual([["ui-heading", "Runs of the release pipeline"], ["ui-badge", "Runner"]]);
    expect(kids(actions).map((n) => n.tag)).toEqual(["ui-icon-button"]);
  });

  it("puts a lent panel's headings under its h3 title: the slot shifts them by 2", async () => {
    const b = new FakeBackend([dash([panel("p_r", "runner", "runs", "Runs", 2)])]);
    b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
    await start(b);
    const { title } = headOf("Runs, lent by Runner");
    expect(kids(title)[0]?.props.level).toBe(3);
    // The lent view's level 2 (a heading, a `ui-empty` or `ui-error-state` title) is then an h4.
    expect(shell.one("ui-slot").props.headingOffset).toBe(2);
  });

  it("is kept, with its title's handle and its pencil, when the panel is widened and renamed", async () => {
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
    expect(shell.one("ui-icon-button", { icon: "pencil" })).toMatchObject({ id: pencil.id, props: { label: "Edit Plan: size, place, removal" } });
    expect(shell.one("ui-grid-cell", { key: "p_n" }).props).toMatchObject({ columns: 4, label: "Plan" });
    // Nothing of the head's rows was taken out or put in: the wide panel has the nodes the narrow one had.
    const rows = new Set([after.head.id, after.title.id, after.actions.id]);
    expect(shell.records.slice(drawn).filter((r) => (r.op === "insert" || r.op === "remove") && rows.has(r.parent))).toEqual([]);
    expect(after.head.props.wrap).toBe(true);
  });
});
