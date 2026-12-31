// @vitest-environment jsdom
// A headed tab page whose body is what scrolls (`pinned`, tailwind.css; PINNED in
// ui/plugins/viewLook.ts): the header stays outside the scrolling box, so the scroll bar starts at
// its bottom edge (a dashboard). Only in the shapes that variant names, the header and one body in
// their parent, then only dialogs, through only-child stacks; any other page keeps the header
// sticking to the page (`page-head`).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
// As written: `?raw` skips the breakpoints' expansion (vite.config.ts).
import tailwindCss from "../src/styles/tailwind.css?raw";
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
const { PINNED, TAB_PAGE } = await import("../src/ui/plugins/viewLook");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
const clear = () => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; worker.posted = []; };
afterEach(clear);

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: (Wire | { id: string; kind: "text"; data: string })[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire["children"] = []): Wire => ({ id, kind: "element", tag, props, events: [], children });
const text = (id: string, data: string) => ({ id, kind: "text" as const, data });

/** The view drawn in a tab's page, as PluginTabPage draws it. */
async function mount(...nodes: Wire[]): Promise<HTMLElement> {
  clear();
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

/** A custom variant's condition or selectors, as tailwind.css writes them. */
function variant(name: string): string {
  const found = new RegExp(`@custom-variant ${name} \\((.*)\\);`).exec(tailwindCss)?.[1];
  if (found === undefined) throw new Error(`no ${name} variant`);
  return found;
}
const pinned = () => variant("pinned").replace(/^&/, "*");
const need = <T extends Element>(found: T | null): T => {
  if (!found) throw new Error("not found");
  return found;
};
const nodesOf = (page: HTMLElement, name: string) => [...page.querySelectorAll<HTMLElement>(variant(name).replaceAll("&", ":scope"))];
const ids = (page: HTMLElement, name: string) => nodesOf(page, name).map((n) => n.dataset.node ?? n.className.split(" ")[0]);

const header = (id = "h") => el(id, "ui-page-header", { title: "Dashboard", icon: "layout-dashboard" });
const grid = (children: Wire[] = []) => el("g", "ui-grid", { columns: 4, fixedRows: true, label: "Panels" }, children);
const note = () => el("c", "ui-grid-cell", { key: "p_n", column: 1, row: 1, columns: 1, rows: 1 }, [el("cm", "ui-markdown", { text: "A note" })]);
/** The Dashboard's tree (plugins/dashboard/views/page.ts): root > [header, body > [grid, overlays]]. */
const dashboard = (cells: Wire[] = []) => el("r", "ui-stack", { gap: 0 }, [header(), el("b", "ui-stack", { gap: 3, pad: 3 }, [el("m", "ui-stack", { gap: 2 }, [grid(cells)]), el("o", "ui-stack")])]);
const body = (id = "b") => el(id, "ui-stack", { gap: 3, pad: 3 }, [el(`${id}t`, "ui-text", {}, [text(`${id}x`, "Body")])]);

describe("a tab page whose body scrolls under its header", () => {
  it("lays out the column to the header's parent and lets the body after the header scroll", () => {
    const c = TAB_PAGE.split(/\s+/);
    expect(c).toEqual(expect.arrayContaining(PINNED.split(/\s+/)));
    expect(c).toEqual(expect.arrayContaining([
      "pinned:page-column:flex", "pinned:page-column:flex-col", "pinned:page-column:min-block-0", "pinned:page-column:flex-[1_1_0]",
      "pinned:page-body:min-block-0", "pinned:page-body:flex-[1_1_0]", "pinned:page-body:overflow-auto",
    ]));
    // The sticky header stays for the shapes left as they were.
    expect(c).toEqual(expect.arrayContaining(["page-head:sticky", "headed:[scroll-padding-block-start:3.5rem]"]));
  });

  it("passes no inline padding on down the column, so an unpadded body clips nothing", () => {
    expect(TAB_PAGE.split(/\s+/)).toContain("pinned:page-column:[--pad-inline:0px]");
  });

  it("is a dashboard's page: its body is the box that scrolls, the header outside it", async () => {
    const page = await mount(dashboard());
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-body")).toEqual(["b"]);
    expect(ids(page, "page-column")).toEqual(["remote-view", "remote-root", "r"]);
    const scroller = nodesOf(page, "page-body")[0];
    expect(scroller?.querySelector(".ui-page-header")).toBeNull();
    expect(scroller?.previousElementSibling?.classList.contains("ui-page-header")).toBe(true);
  });

  it("is a dashboard whose panel holds a Note's Markdown, though that makes the page fill", async () => {
    const page = await mount(dashboard([note()]));
    expect(page.matches(variant("fills").replace(/^&/, "*"))).toBe(true);
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-body")).toEqual(["b"]);
  });

  it("is a content view with its header in the root, or two stacks deep", async () => {
    let page = await mount(header(), body());
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-body")).toEqual(["b"]);
    expect(ids(page, "page-column")).toEqual(["remote-view", "remote-root"]);
    page = await mount(el("r", "ui-stack", { gap: 0 }, [el("s", "ui-stack", { gap: 0 }, [header(), body()])]));
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-column")).toEqual(["remote-view", "remote-root", "r", "s"]);
  });

  it("is a page whose dialogs come after its body: the Map's, and the Calendar's in a stack of their own", async () => {
    const formDialog = el("f", "ui-form-dialog", { open: false, title: "Add", submitLabel: "Add", cancelLabel: "Cancel" });
    const confirm = el("k", "ui-confirm", { open: false, title: "", tone: "danger", confirmLabel: "Delete", cancelLabel: "Cancel" });
    let page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), body(), formDialog, confirm]));
    expect([...need(page.querySelector("[data-node=r]")).children].map((c) => c.tagName)).toEqual(["HEADER", "DIV", "DIALOG", "DIALOG"]);
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-body")).toEqual(["b"]);
    page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), body(), el("d", "ui-stack", { gap: 0 })]));
    expect(page.matches(pinned())).toBe(true);
    page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), body(), el("d", "ui-stack", { gap: 0 }, [el("q", "ui-dialog", { open: false, title: "Event" })])]));
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-body")).toEqual(["b"]);
  });

  it("is a page that fills for a widget: a Wiki page's Markdown, a form's scroll box", async () => {
    let page = await mount(el("r", "ui-stack", { gap: 0 }, [el("m", "ui-stack", { gap: 0 }, [header(), el("b", "ui-stack", { gap: 3, pad: 3 }, [el("md", "ui-markdown", { text: "Text" })])])]));
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-body")).toEqual(["b"]);
    page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), el("s", "ui-scroll", { label: "List" }, [body()])]));
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-body")).toEqual(["s"]);
  });

  it("leaves a stack inside the body out of the column, a detail's header in it too", async () => {
    const page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), el("b", "ui-stack", {}, [el("d", "ui-stack", {}, [header("h2"), body("x")])])]));
    expect(page.matches(pinned())).toBe(true);
    expect(ids(page, "page-column")).toEqual(["remote-view", "remote-root", "r"]);
    expect(ids(page, "page-body")).toEqual(["b"]);
  });

  it("is not a page with more than a body after its header (the Monitor's tabs, a footer), nor a stack beside the header's", async () => {
    let page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), el("t", "ui-stack", { padInline: 3 }, [el("tt", "ui-text", {}, [text("tx", "Tabs")])]), body()]));
    expect(page.matches(pinned())).toBe(false);
    // The header still sticks there.
    expect(page.querySelectorAll(variant("page-head").replaceAll("&", ":scope"))).toHaveLength(1);
    page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), body(), el("w", "ui-row", {}, [el("wt", "ui-text", {}, [text("wx", "Footer")])])]));
    expect(page.matches(pinned())).toBe(false);
    // A stack after the body that holds more than dialogs takes room: not pinned.
    page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), body(), el("d", "ui-stack", { gap: 0 }, [el("q", "ui-dialog", { open: false, title: "Event" }), el("dt", "ui-text", {}, [text("dx", "More")])])]));
    expect(page.matches(pinned())).toBe(false);
    page = await mount(el("r", "ui-stack", { gap: 0 }, [el("s", "ui-stack", { gap: 0 }, [header(), body()]), body("f")]));
    expect(page.matches(pinned())).toBe(false);
    page = await mount(el("r", "ui-stack", { gap: 0 }, [body("n"), header()]));
    expect(page.matches(pinned())).toBe(false);
    // A header followed by dialogs only has no body to scroll.
    page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), el("q", "ui-dialog", { open: false, title: "Event" })]));
    expect(page.matches(pinned())).toBe(false);
  });

  it("is not a page with a box of its own width", async () => {
    const page = await mount(el("r", "ui-stack", { gap: 0 }, [header(), el("p", "ui-panel", { label: "Mockup" }, [el("w", "ui-scroll", { label: "Mockup", contentWidth: 1280 }, [body()])])]));
    expect(page.querySelector(".ui-scroll-wide")).not.toBeNull();
    expect(page.matches(pinned())).toBe(false);
  });
});
