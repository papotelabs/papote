// @vitest-environment jsdom
// A page header at the edges of its tab and with a menu of its own: the `headed` variant of
// tailwind.css (a tab page whose view opens with its `ui-page-header` drops its padding, TAB_PAGE),
// its `fills` variant for a page whose body is a scroll box (two shapes, no deeper), and a header's
// `menu` / `menuContext` (right-click and the Menu key open the place; its wand ends the title row,
// after the actions, unless a `wandSlot` inside takes it), as a `ui-stack`'s.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import type { MenuRequest } from "../src/state/shellMenu";
// As written: `?raw` skips the breakpoints' expansion (vite.config.ts).
import tailwindCss from "../src/styles/tailwind.css?raw";
import { FakeWorker } from "./fakes";

const worker = new FakeWorker();
const opened: MenuRequest[] = [];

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
vi.mock("../src/state/shellMenu", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/shellMenu")>()),
  openShellMenu: (r: MenuRequest) => { opened.push(r); },
}));
// The wand as a plain mark of its place and facts: whether a preset exists is not this test's.
vi.mock("../src/ui/plugins/WandButton", () => ({
  WandButton: (p: { place: string; context: Record<string, unknown> }) => {
    const b = document.createElement("button");
    b.dataset.action = "prepared-wand";
    b.dataset.place = p.place;
    b.dataset.context = JSON.stringify(p.context);
    return b;
  },
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");
const { TAB_PAGE } = await import("../src/ui/plugins/viewLook");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; worker.posted = []; opened.length = 0; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: (Wire | { id: string; kind: "text"; data: string })[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire["children"] = [], events: string[] = []): Wire => ({ id, kind: "element", tag, props, events, children });
const text = (id: string, data: string) => ({ id, kind: "text" as const, data });

/** The view drawn in a tab's page, as PluginTabPage draws it. */
async function mount(...nodes: Wire[]): Promise<HTMLElement> {
  const page = document.createElement("main");
  page.className = TAB_PAGE;
  document.body.append(page);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "p", pluginName: "P", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), page);
  await flush();
  worker.emit({ t: "mutations", records: nodes.map((node, index) => ({ op: "insert", parent: "~", index, node })) });
  await flush();
  return page;
}

const events = () => worker.posted.flatMap((m) => {
  const e = m as { t: string; name?: string };
  return e.t === "event" ? [e.name] : [];
});
const need = <T extends Element>(found: T | null, what: string): T => {
  if (!found) throw new Error(`no ${what}`);
  return found;
};

/** The `headed` variant's condition, as tailwind.css writes it, as a selector of the page. */
function headedSelector(): string {
  const found = /@custom-variant headed \((.*)\);/.exec(tailwindCss)?.[1];
  if (found === undefined) throw new Error("no headed variant");
  return found.replace(/^&/, "*");
}

describe("a tab page that opens with its page header", () => {
  const header = (id = "h") => el(id, "ui-page-header", { title: "Dice", icon: "dices" });
  const body = (id = "b") => el(id, "ui-stack", { gap: 3, pad: 3 }, [el(`${id}t`, "ui-text", {}, [text(`${id}x`, "Body")])]);

  it("drops its padding, as a page that fills does", () => {
    expect(TAB_PAGE).toContain("headed:p-0");
    expect(TAB_PAGE).toContain("fills:p-0");
  });

  it("is headed with the header first in the view, in its root stack (Dice, Claude) or two stacks deep (a Wiki page)", async () => {
    const selector = headedSelector();
    expect((await mount(header(), body())).matches(selector)).toBe(true);
    dispose?.(); document.body.innerHTML = "";
    expect((await mount(el("r", "ui-stack", { gap: 0 }, [header(), body()]))).matches(selector)).toBe(true);
    dispose?.(); document.body.innerHTML = "";
    const wikiPage = el("r", "ui-stack", { gap: 0 }, [el("m", "ui-stack", { gap: 0, menu: "p.page", menuContext: { id: "x" } }, [header(), body()])]);
    expect((await mount(wikiPage)).matches(selector)).toBe(true);
  });

  it("is not headed when the header comes after something, or there is none", async () => {
    const selector = headedSelector();
    expect((await mount(el("r", "ui-stack", { gap: 0 }, [el("n", "ui-text", {}, [text("nx", "Note")]), header()]))).matches(selector)).toBe(false);
    dispose?.(); document.body.innerHTML = "";
    expect((await mount(body())).matches(selector)).toBe(false);
  });
});

/** The `fills` variant's condition, as tailwind.css writes it, as a selector of the page. */
function fillsSelector(): string {
  const found = /@custom-variant fills \((.*)\);/.exec(tailwindCss)?.[1];
  if (found === undefined) throw new Error("no fills variant");
  return found.replace(/^&/, "*");
}

describe("a tab page whose body is a scroll box", () => {
  const scroll = (id = "s") => el(id, "ui-scroll", { label: "Form" }, [el(`${id}t`, "ui-text", {}, [text(`${id}x`, "Fields")])]);
  const row = (id: string) => el(id, "ui-row", {}, [el(`${id}t`, "ui-text", {}, [text(`${id}x`, id)])]);
  const again = () => { dispose?.(); document.body.innerHTML = ""; };

  it("fills with the scroll box straight under the root, beside the view's other nodes", async () => {
    const selector = fillsSelector();
    expect((await mount(scroll())).matches(selector)).toBe(true);
    again();
    expect((await mount(scroll(), el("d", "ui-stack", { gap: 0 }))).matches(selector)).toBe(true);
  });

  it("fills with the scroll box in a stack of the root: a header, the box, a footer", async () => {
    const page = await mount(el("c", "ui-stack", { gap: 0 }, [row("head"), scroll(), row("foot")]));
    expect(page.matches(fillsSelector())).toBe(true);
    // What TAB_PAGE's own selectors reach: the column and its scroll box, not the header or the footer.
    const column = need(page.querySelector(":scope > .remote-view > .remote-root > .ui-stack"), "column");
    expect(column.querySelector(":scope > .ui-scroll")).not.toBeNull();
    expect([...column.children].map((c) => c.classList.contains("ui-row"))).toEqual([true, false, true]);
  });

  it("does not fill for a scroll box deeper: two stacks down, or in a panel (a short box in a content page)", async () => {
    const selector = fillsSelector();
    const deep = el("r", "ui-stack", { gap: 3 }, [el("b", "ui-stack", { gap: 2 }, [row("note"), scroll()])]);
    expect((await mount(deep)).matches(selector)).toBe(false);
    again();
    expect((await mount(el("r", "ui-stack", {}, [el("p", "ui-panel", { label: "Last rolls" }, [scroll()])]))).matches(selector)).toBe(false);
    again();
    expect((await mount(el("r", "ui-stack", {}, [row("only")]))).matches(selector)).toBe(false);
  });

  it("still fills for a widget sized by its container, at any depth", async () => {
    const deep = el("r", "ui-stack", {}, [el("b", "ui-stack", {}, [el("m", "ui-markdown", { text: "Text" })])]);
    expect((await mount(deep)).matches(fillsSelector())).toBe(true);
  });

  it("keeps a column's footer in sight in a splitter's region, one or two stacks down", async () => {
    const column = (id: string) => el(id, "ui-stack", { gap: 0 }, [row(`${id}h`), scroll(`${id}s`), row(`${id}f`)]);
    const page = await mount(el("sp", "ui-splitter", { label: "Split", value: 40, min: 20, max: 60 }, [column("a"), el("o", "ui-stack", { gap: 0 }, [column("b")])]));
    const regions = [...page.querySelectorAll<HTMLElement>(".ui-splitter-region")];
    expect(regions).toHaveLength(2);
    const look = (regions[0]?.className ?? "").split(/\s+/);
    // The stacks on the way to the box take the region's height and may shrink; the box takes the room left.
    expect(look).toEqual(expect.arrayContaining([
      "[&>.ui-stack:has(>.ui-scroll,>.ui-stack>.ui-scroll)]:min-block-0", "[&>.ui-stack:has(>.ui-scroll,>.ui-stack>.ui-scroll)]:flex-[1_1_auto]",
      "[&>.ui-stack>.ui-stack:has(>.ui-scroll)]:min-block-0", "[&>.ui-stack>.ui-stack:has(>.ui-scroll)]:flex-[1_1_auto]",
      "[&>.ui-stack>.ui-scroll]:flex-[1_1_auto]", "[&>.ui-stack>.ui-stack>.ui-scroll]:flex-[1_1_auto]",
    ]));
    // Those selectors, on the regions drawn: each reaches its column's stacks and scroll box.
    expect(regions[0]?.querySelector(":scope > .ui-stack:has(> .ui-scroll, > .ui-stack > .ui-scroll) > .ui-scroll")).not.toBeNull();
    expect(regions[1]?.querySelector(":scope > .ui-stack:has(> .ui-scroll, > .ui-stack > .ui-scroll) > .ui-stack:has(> .ui-scroll) > .ui-scroll")).not.toBeNull();
  });
});

describe("a page header's menu", () => {
  const toolbar = (children: Wire[] = []) => el("tb", "ui-page-toolbar", { label: "Actions", items: [{ key: "copy", label: "Copy" }] }, children, ["press"]);
  const fileHeader = (props: Record<string, unknown>, children: Wire[] = [toolbar()]) =>
    el("h", "ui-page-header", { title: "src/main.rs", truncate: "middle", ...props }, children);

  it("opens its place with its facts on a right-click, and the view gets no contextmenu", async () => {
    const page = await mount(fileHeader({ menu: "p.editor", menuContext: { path: "src/main.rs" } }));
    const title = need(page.querySelector<HTMLElement>(".ui-page-title"), "title");
    title.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 30, clientY: 12 }));
    expect(opened).toHaveLength(1);
    expect(opened[0]).toMatchObject({ workspace: "w", owner: "p", context: { path: "src/main.rs" }, at: { x: 30, y: 12 } });
    expect(opened[0]?.place).toContain("editor");
    await flush();
    expect(events()).not.toContain("contextmenu");
  });

  it("opens it on Shift+F10 too", async () => {
    const page = await mount(fileHeader({ menu: "p.editor", menuContext: { path: "a.rs" } }));
    const header = need(page.querySelector<HTMLElement>("header.ui-page-header"), "header");
    header.dispatchEvent(new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true, cancelable: true }));
    expect(opened).toHaveLength(1);
  });

  it("draws its wand at the end of the title row, after the actions", async () => {
    const page = await mount(fileHeader({ menu: "p.editor", menuContext: { path: "src/main.rs" } }));
    const row = need(page.querySelector<HTMLElement>(".ui-page-header-row"), "title row");
    const end = need(row.querySelector<HTMLElement>(":scope > .ui-page-header-end"), "row's end");
    const wand = need(end.querySelector<HTMLElement>("[data-action=prepared-wand]"), "wand");
    expect(JSON.parse(wand.dataset.context ?? "{}")).toEqual({ path: "src/main.rs" });
    // After the actions in the row's order, and the only wand of the header.
    const actions = need(row.querySelector(".ui-page-toolbar-actions"), "actions");
    expect(actions.compareDocumentPosition(end) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(page.querySelectorAll("[data-action=prepared-wand]")).toHaveLength(1);
  });

  it("draws no wand and takes no right-click without a menu", async () => {
    const page = await mount(fileHeader({}));
    const end = need(page.querySelector<HTMLElement>(".ui-page-header-end"), "row's end");
    expect(end.childElementCount).toBe(0);
    const click = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    need(page.querySelector<HTMLElement>(".ui-page-title"), "title").dispatchEvent(click);
    await flush();
    expect(opened).toHaveLength(0);
    // Left to what is around it (a `ui-stack` with a menu, the shell's own).
    expect(click.defaultPrevented).toBe(false);
  });

  it("follows its menu as the view sets and clears it", async () => {
    const page = await mount(fileHeader({}));
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "h", name: "menu", value: "p.editor" }, { op: "prop", id: "h", name: "menuContext", value: { path: "b.rs" } }] });
    await flush();
    expect(page.querySelector("[data-action=prepared-wand]")).not.toBeNull();
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "h", name: "menu", value: null }] });
    await flush();
    expect(page.querySelector("[data-action=prepared-wand]")).toBeNull();
  });

  it("gives its wand to a wandSlot inside it", async () => {
    const slot = el("slot", "ui-row", { wandSlot: true }, [el("c", "ui-chip", { label: "Mode" })]);
    const page = await mount(fileHeader({ menu: "p.editor", menuContext: { path: "a.rs" } }, [toolbar([slot])]));
    const wands = [...page.querySelectorAll("[data-action=prepared-wand]")];
    expect(wands).toHaveLength(1);
    expect(wands[0]?.closest("[data-node=slot]")).not.toBeNull();
    expect(need(page.querySelector(".ui-page-header-end"), "row's end").childElementCount).toBe(0);
  });
});
