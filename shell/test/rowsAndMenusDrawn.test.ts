// @vitest-environment jsdom
// A view's tables, menus and cards drawn by the bridge (ui/plugins/RemoteTable.tsx, RemoteMenu.tsx,
// RemoteData.tsx) and the tree's check of a menu's depth (plugins/tree.ts): row presses and menus,
// span rows, rows that move (the view owns the order), a first cell's grip and tree lead on its
// content's line, menu headings and submenus, a card's header.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { ViewTree } from "../src/plugins/tree";
import { FakeWorker } from "./fakes";

const worker = new FakeWorker();

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => worker,
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; worker.posted = []; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: (Wire | { id: string; kind: "text"; data: string })[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire["children"] = [], events: string[] = []): Wire => ({ id, kind: "element", tag, props, events, children });
const text = (id: string, data: string) => ({ id, kind: "text" as const, data });

async function mount(...nodes: Wire[]) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "p", pluginName: "P", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: nodes.map((node, index) => ({ op: "insert", parent: "~", index, node })) });
  await flush();
  return host;
}

/** The events the shell posted to the view, as `name` and payload. */
const events = () => worker.posted.flatMap((m) => {
  const e = m as { t: string; name?: string; payload?: unknown };
  return e.t === "event" ? [{ name: e.name, payload: e.payload }] : [];
});
const key = (target: Element, k: string, mods: KeyboardEventInit = {}) => {
  target.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...mods }));
};
const need = <T extends Element>(found: T | null, what: string): T => {
  if (!found) throw new Error(`no ${what}`);
  return found;
};

describe("a menu's depth", () => {
  const item = (id: string, children: Wire[] = []) => el(id, "ui-menu-item", { label: id }, children);
  it("takes submenus three levels deep and refuses a fourth, sent whole or later", () => {
    const tree = new ViewTree();
    const three = el("m", "ui-menu", { label: "M" }, [item("a", [item("b", [item("c")])])]);
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: three }])).toEqual([]);
    expect(tree.apply([{ op: "insert", parent: "c", index: 0, node: item("d") }])[0]?.code).toBe("bad-node");
    const four = el("n", "ui-menu", { label: "N" }, [item("e", [item("f", [item("g", [item("h")])])])]);
    expect(tree.apply([{ op: "insert", parent: "~", index: 1, node: four }])[0]?.code).toBe("bad-node");
    // A heading goes in a submenu too, and a card holds one header at most.
    expect(tree.apply([{ op: "insert", parent: "b", index: 0, node: el("hd", "ui-menu-heading", { label: "H" }) }])).toEqual([]);
    const card = el("k", "ui-card", {}, [el("h1", "ui-card-header"), el("h2", "ui-card-header")]);
    expect(tree.apply([{ op: "insert", parent: "~", index: 2, node: card }])[0]?.code).toBe("bad-node");
  });
});

describe("a table's rows", () => {
  const columns = [{ label: "Run" }, { label: "State" }];
  const rows = (prefix = "") => [
    el(`${prefix}r1`, "ui-table-row", { key: "r1", expandable: true, expanded: true, menuContext: { run: "r1" } }, [text(`${prefix}t1`, "Build"), text(`${prefix}t2`, "done")]),
    el(`${prefix}r1log`, "ui-table-row", { key: "r1-log", span: true, detailOf: "r1" }, [el(`${prefix}log`, "ui-text", {}, [text(`${prefix}t3`, "log lines")])]),
    el(`${prefix}r2`, "ui-table-row", { key: "r2" }, [text(`${prefix}t4`, "Test"), text(`${prefix}t5`, "running")]),
  ];

  it("send rowclick for a click, Enter and Space, and rowcontextmenu for a right-click and Shift+F10", async () => {
    const host = await mount(el("t", "ui-table", { label: "Runs", columns }, rows(), ["rowclick", "rowcontextmenu"]));
    const table = need(host.querySelector("table"), "table");
    expect(table.getAttribute("role")).toBe("grid");
    const r2 = need(host.querySelector<HTMLElement>('tr[data-key="r2"]'), "row r2");
    expect(r2.getAttribute("role")).toBe("row");
    r2.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    r2.focus();
    key(r2, "Enter");
    key(r2, " ");
    r2.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 30, clientY: 40 }));
    key(r2, "F10", { shiftKey: true });
    expect(events().map((e) => e.name)).toEqual(["rowclick", "rowclick", "rowclick", "rowcontextmenu", "rowcontextmenu"]);
    expect(events()[0]?.payload).toEqual({ key: "r2", via: "mouse" });
    expect(events()[1]?.payload).toEqual({ key: "r2", via: "key" });
    expect(events()[3]?.payload).toMatchObject({ key: "r2", via: "mouse" });
    expect(events()[4]?.payload).toMatchObject({ key: "r2", via: "key" });
  });

  it("draw a span row as one cell across the columns, which the row it details controls", async () => {
    const host = await mount(el("t", "ui-table", { label: "Runs", columns }, rows()));
    const span = need(host.querySelector<HTMLTableRowElement>("tr[data-span]"), "span row");
    expect(span.cells).toHaveLength(1);
    expect(span.cells[0]?.colSpan).toBe(2);
    expect(span.textContent).toBe("log lines");
    expect(host.querySelector('tr[data-key="r1"]')?.getAttribute("aria-controls")).toBe(span.id);
    // Not listened to, not selectable, not moving: plain rows, a plain table.
    expect(host.querySelector("table")?.getAttribute("role")).toBeNull();
  });

  it("move by Alt+↓ as the view says: the event first, the focus and the words once it redraws", async () => {
    const host = await mount(el("t", "ui-table", { label: "Runs", columns, reorderable: true }, rows(), ["reorder"]));
    expect(host.querySelectorAll("tr[data-reorder] [data-row-grip]")).toHaveLength(2);
    expect(host.querySelector("tr[data-span] [data-row-grip]")).toBeNull();
    const r1 = need(host.querySelector<HTMLElement>('tr[data-key="r1"]'), "row r1");
    expect(r1.getAttribute("aria-keyshortcuts")).toBe("Alt+ArrowUp Alt+ArrowDown");
    r1.focus();
    key(r1, "ArrowDown", { altKey: true });
    expect(events()).toEqual([{ name: "reorder", payload: { key: "r1", from: 0, to: 1, before: null } }]);
    // The shell moved nothing.
    const drawnOrder = () => [...host.querySelectorAll("tbody tr")].map((r) => r.getAttribute("data-key") ?? "span");
    expect(drawnOrder()).toEqual(["r1", "span", "r2"]);
    // The view sends the rows again in its new order: new nodes, r2 first.
    const [n1, n1log, n2] = rows("x");
    worker.emit({ t: "mutations", records: [
      { op: "remove", parent: "t", index: 0 }, { op: "remove", parent: "t", index: 0 }, { op: "remove", parent: "t", index: 0 },
      { op: "insert", parent: "t", index: 0, node: n2 }, { op: "insert", parent: "t", index: 1, node: n1 }, { op: "insert", parent: "t", index: 2, node: n1log },
    ] });
    await flush();
    expect(drawnOrder()).toEqual(["r2", "r1", "span"]);
    expect(document.activeElement?.getAttribute("data-key")).toBe("r1");
    expect(host.querySelector("[role=status]")?.textContent).toBe("Moved to position 2 of 2");
  });
});

describe("a table's first cell", () => {
  const columns = [{ label: "Name" }, { label: "State" }];
  /** The first cell's line: its start (grip, guides, chevron), then its content's box, in that order. */
  const lineOf = (host: HTMLElement, rowKey: string) => {
    const cell = need(host.querySelector<HTMLTableCellElement>(`tr[data-key="${rowKey}"] > td`), `first cell of ${rowKey}`);
    return { cell, line: cell.querySelector<HTMLElement>(":scope > .ui-table-line"), body: cell.querySelector<HTMLElement>(":scope > .ui-table-line > .ui-table-line-body") };
  };
  const tree = () => [
    el("p", "ui-table-row", { key: "p", expandable: true, expanded: true }, [text("pt", "parent"), text("ps", "up")]),
    el("c", "ui-table-row", { key: "c", depth: 1, expandable: true, expanded: false }, [el("cn", "ui-stack", {}, [el("ct", "ui-text", {}, [text("ctt", "child")])]), text("cs", "up")]),
    el("g", "ui-table-row", { key: "g", kind: "group", depth: 1 }, [text("gt", "group"), text("gs", "")]),
    el("plain", "ui-table-row", { key: "plain" }, [text("pl", "plain"), text("pls", "up")]),
  ];

  it("puts a tree row's guides and chevron and its content, a block too, on one line that does not wrap", async () => {
    const host = await mount(el("t", "ui-table", { label: "Processes", columns }, tree(), ["toggle"]));
    const child = lineOf(host, "c");
    const line = need(child.line, "line of c");
    expect(line.className.split(" ")).toEqual(expect.arrayContaining(["flex", "items-center"]));
    expect(line.className).not.toContain("wrap");
    // The lead (two guides: the level and the chevron's place) comes first, the content's box last and taking the room left.
    expect([...line.children].map((c) => c.classList.contains("ui-table-line-body"))).toEqual([false, true]);
    expect(line.querySelectorAll("button[aria-expanded=false]")).toHaveLength(1);
    const body = need(child.body, "body of c");
    expect(body.className.split(" ")).toEqual(expect.arrayContaining(["min-inline-0", "flex-auto"]));
    expect(body.querySelector(".ui-stack")?.textContent).toBe("child");
    expect(need(lineOf(host, "p").body, "body of p").textContent).toBe("parent");
    // A group row at a depth: its guide and its leaf's space on the line too, no chevron.
    const group = lineOf(host, "g");
    expect(need(group.body, "body of g").textContent).toBe("group");
    expect(group.line?.querySelector("button")).toBeNull();
    // The chevron still folds the row.
    need(line.querySelector<HTMLButtonElement>("button"), "chevron").click();
    expect(events()).toEqual([{ name: "toggle", payload: { key: "c", expanded: true } }]);
  });

  it("leaves a cell with no lead nor grip as it was: its content right in the cell", async () => {
    const host = await mount(el("t", "ui-table", { label: "Processes", columns }, tree()));
    const plain = lineOf(host, "plain");
    expect(plain.line).toBeNull();
    expect(plain.cell.children).toHaveLength(0);
    expect(plain.cell.textContent).toBe("plain");
    // Only the first cell has a lead: the others are plain.
    expect(host.querySelectorAll(".ui-table-line")).toHaveLength(3);
    expect(host.querySelector("tr > td + td .ui-table-line")).toBeNull();
  });

  it("puts a movable row's grip on its content's line, before the lead", async () => {
    const rows = [
      el("a", "ui-table-row", { key: "a" }, [el("al", "ui-link", { href: "", truncate: true }, [text("at", "alpha")]), text("as", "up")]),
      el("b", "ui-table-row", { key: "b", depth: 1 }, [text("bt", "beta"), text("bs", "up")]),
    ];
    const host = await mount(el("t", "ui-table", { label: "Runs", columns, reorderable: true }, rows, ["reorder"]));
    const a = need(lineOf(host, "a").line, "line of a");
    expect(a.firstElementChild?.hasAttribute("data-row-grip")).toBe(true);
    expect(a.lastElementChild?.textContent).toBe("alpha");
    const b = need(lineOf(host, "b").line, "line of b");
    const [grip, lead, body] = [...b.children];
    expect([grip?.hasAttribute("data-row-grip"), lead?.querySelectorAll(".inline-4").length, body?.textContent]).toEqual([true, 2, "beta"]);
  });
});

describe("a menu with headings and a submenu", () => {
  const menu = () => el("m", "ui-menu", { label: "Actions", open: true, at: { x: 0, y: 0 } }, [
    el("h", "ui-menu-heading", { label: "Run" }),
    el("start", "ui-menu-item", { label: "Start" }, [], ["select"]),
    el("move", "ui-menu-item", { label: "Move to" }, [
      el("left", "ui-menu-item", { label: "Left" }, [], ["select"]),
      el("right", "ui-menu-item", { label: "Right" }, [], ["select"]),
    ], ["select"]),
  ], ["close"]);

  it("groups the items under a heading, which is not an item", async () => {
    await mount(menu());
    const group = need(document.querySelector("[role=menu] [role=group]"), "group");
    expect(document.getElementById(group.getAttribute("aria-labelledby") ?? "")?.textContent).toBe("Run");
    expect([...group.querySelectorAll("[role=menuitem]")].map((i) => i.textContent)).toEqual(["Start", "Move to›"]);
  });

  it("opens the submenu with → and sends nothing for it, closes it with ←, and closes the whole menu on a choice in it", async () => {
    await mount(menu());
    const move = need(document.querySelector<HTMLElement>('[data-node="move"]'), "submenu item");
    expect(move.getAttribute("aria-haspopup")).toBe("menu");
    key(move, "ArrowRight");
    await flush();
    const sub = need(document.querySelector<HTMLElement>("[data-submenu=move]"), "submenu");
    expect(sub.getAttribute("aria-label")).toBe("Move to");
    expect(move.getAttribute("aria-expanded")).toBe("true");
    expect(events()).toEqual([]);
    key(need(sub.querySelector('[data-node="left"]'), "left"), "ArrowLeft");
    await flush();
    expect(document.querySelector("[data-submenu=move]")).toBeNull();
    move.click();
    await flush();
    need(document.querySelector<HTMLElement>('[data-submenu=move] [data-node="right"]'), "right").click();
    await flush();
    expect(events()).toEqual([{ name: "select", payload: null }, { name: "close", payload: { reason: "select" } }]);
    expect(document.querySelector("[role=menu]")).toBeNull();
  });

  it("closes a submenu before its first frame with no late read of it (no stale <Show> value)", async () => {
    // The test runs the frames itself: jsdom's own come at a pace set by the machine, so the
    // menu's first frame could land after the submenu closed and take the focus back to "Start".
    const frames = new Map<number, FrameRequestCallback>();
    let last = 0;
    const raf = vi.spyOn(globalThis, "requestAnimationFrame").mockImplementation((cb) => { frames.set(++last, cb); return last; });
    const caf = vi.spyOn(globalThis, "cancelAnimationFrame").mockImplementation((id) => { frames.delete(id); });
    const runFrames = () => { const due = [...frames.values()]; frames.clear(); for (const cb of due) cb(0); };
    try {
      await mount(menu());
      runFrames();
      const move = need(document.querySelector<HTMLElement>('[data-node="move"]'), "submenu item");
      key(move, "ArrowRight");
      const sub = need(document.querySelector<HTMLElement>("[data-submenu=move]"), "submenu");
      key(need(sub.querySelector('[data-node="left"]'), "left"), "ArrowLeft");
      expect(document.querySelector("[data-submenu=move]")).toBeNull();
      // The frame that would have moved focus in: it read the closed submenu's `focus` and threw.
      runFrames();
      await flush();
      expect(document.activeElement).toBe(move);
    } finally {
      raf.mockRestore();
      caf.mockRestore();
    }
  });
});

describe("the library's badge", () => {
  it("draws a dot before its icon and text with mark, hidden from assistive software", async () => {
    const { Badge } = await import("../src/ui/lib/layout");
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Badge, { tone: "success", mark: true, icon: "check", children: "Running" }), host);
    const badge = need(host.querySelector("strong.ui-badge"), "badge");
    const [dot, icon] = [...badge.children];
    expect(dot?.getAttribute("aria-hidden")).toBe("true");
    expect(dot?.classList.contains("ui-badge-mark")).toBe(true);
    expect(icon?.getAttribute("data-icon")).toBe("check");
    expect(badge.textContent).toBe("Running");
    expect(badge.hasAttribute("data-mark")).toBe(true);
  });
});

describe("a card", () => {
  it("without a title nor actions is a plain bordered box; with a header, draws it in the head", async () => {
    const host = await mount(
      el("c1", "ui-card", {}, [text("b1", "plain body")]),
      el("c2", "ui-card", { label: "Disk" }, [el("hd", "ui-card-header", {}, [el("bd", "ui-badge", { tone: "success" }, [text("ok", "Healthy")])]), text("b2", "body")]),
    );
    const [plain, headed] = [...host.querySelectorAll(".ui-card")];
    expect(plain?.tagName).toBe("DIV");
    expect(plain?.querySelector(".ui-card-head")).toBeNull();
    expect(headed?.tagName).toBe("SECTION");
    expect(headed?.getAttribute("aria-label")).toBe("Disk");
    expect(headed?.querySelector(".ui-card-head .ui-card-header")?.textContent).toBe("Healthy");
    expect(headed?.querySelector(".ui-card-body")?.textContent).toBe("body");
  });
});
