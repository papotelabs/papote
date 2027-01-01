// @vitest-environment jsdom
// A tab page whose body is a `ui-frame` with no height (`framed`, tailwind.css; FRAME_PAGE in
// ui/plugins/viewLook.ts): the frame takes the room left, and only the stacks that hold it grow.
// A frame with a height, a refused one, or one deeper than three stacks (a lent panel in a grid)
// leaves its page as it was.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
// As written: `?raw` skips the breakpoints' expansion (vite.config.ts).
import tailwindCss from "../src/styles/tailwind.css?raw";
import { FakeWorker } from "./fakes";

const ORIGIN = "http://127.0.0.1:8188";
const worker = new FakeWorker();
const world = vi.hoisted((): { snapshot: PluginsSnapshot | undefined } => ({ snapshot: undefined }));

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
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");
const { TAB_PAGE } = await import("../src/ui/plugins/viewLook");

function snapshot(): PluginsSnapshot {
  const added: PluginGrant = { plugin: "p", version: "1.0.0", permissions: { embed: [ORIGIN] } as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
  const view: PluginView = {
    id: "p", name: "P", version: "1.0.0", description: "", added, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [{ id: "tab", title: "Tab", view: "views/tab.js" }],
    status: [], cards: [], panes: [], commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [],
    ui: null, frames: {},
  };
  return { plugins: { p: view } };
}

beforeAll(() => {
  world.snapshot = snapshot();
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
const clear = () => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; worker.posted = []; };
afterEach(clear);

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: Wire[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire[] = []): Wire => ({ id, kind: "element", tag, props, events: [], children });
const frame = (props: Record<string, unknown> = {}, id = "f") => el(id, "ui-frame", { src: `${ORIGIN}/`, title: "ComfyUI", ...props });
const stack = (id: string, children: Wire[] = []) => el(id, "ui-stack", { gap: 0 }, children);
/** ComfyUI's tab (plugins/comfyui/views/tab.ts): root > [bar's region > header, main region > frame, dialog's region]. */
const comfy = (f: Wire = frame()) => stack("r", [stack("t", [el("h", "ui-page-header", { title: "ComfyUI", icon: "image" })]), stack("m", [f]), stack("d")]);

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

/** A custom variant's condition, as tailwind.css writes it, `&` standing for the page. */
function condition(name: string): string {
  const head = `@custom-variant ${name} (`;
  const line = tailwindCss.split("\n").find((l) => l.trim().startsWith(head) && l.trim().endsWith(");"));
  if (line === undefined) throw new Error(`no ${name} variant`);
  return line.trim().slice(head.length, -");".length);
}
/** A condition on the page (`&:has(…)`), as a selector of the page. */
const variant = (name: string) => condition(name).replace(/^&/, "*");
const framed = (page: HTMLElement) => page.matches(variant("framed"));
/** What a selector variant (`& > …, & > …`) names from the page: the test's page is its one `main`. */
const targets = (name: string) => [...document.querySelectorAll<HTMLElement>(condition(name).replaceAll("&", "main"))];
/** The stacks that grow, and the frames (their box's node) whose iframe takes the room left. */
const growing = () => targets("frame-column").map((n) => n.dataset.node);
const filling = () => targets("page-frame").map((n) => n.parentElement?.dataset.node);

describe("a tab page whose body is a frame with no height", () => {
  it("lays out the column to the frame, grows the stacks that hold it, and the frame takes the room left", () => {
    expect(TAB_PAGE.split(/\s+/)).toEqual(expect.arrayContaining([
      "framed:p-0",
      "framed:[&>.remote-view]:flex", "framed:[&>.remote-view]:flex-[1_1_0]", "framed:[&>.remote-view]:flex-col",
      "framed:[&>.remote-view>.remote-root]:flex", "framed:[&>.remote-view>.remote-root]:min-block-0", "framed:[&>.remote-view>.remote-root]:flex-[1_1_0]",
      "framed:frame-column:min-block-0", "framed:frame-column:flex-[1_1_auto]",
      "framed:page-frame:min-block-[12rem]", "framed:page-frame:flex-[1_1_0]",
    ]));
  });

  it("is ComfyUI's page: the frame's stacks grow, the bar's region and the dialog's keep their height", async () => {
    const page = await mount(comfy());
    expect(page.querySelector(".ui-frame-box")?.classList.contains("ui-frame-fill")).toBe(true);
    expect(page.querySelector<HTMLIFrameElement>(".ui-frame-fill > iframe")?.style.blockSize).toBe("100%");
    expect(framed(page)).toBe(true);
    // Not `fills`, which would grow every stack, the bar's region and the empty one too.
    expect(page.matches(variant("fills"))).toBe(false);
    expect(growing()).toEqual(["r", "m"]);
    expect(filling()).toEqual(["f"]);
  });

  it("is a frame in the view's root, or under up to three stacks", async () => {
    expect(framed(await mount(frame()))).toBe(true);
    expect(growing()).toEqual([]);
    expect(filling()).toEqual(["f"]);
    expect(framed(await mount(stack("a", [stack("b", [stack("c", [frame()])])])))).toBe(true);
    expect(growing()).toEqual(["a", "b", "c"]);
    expect(filling()).toEqual(["f"]);
  });

  it("sizes only that frame and its stacks: a deeper frame or one in a grid's cell, in the same page, keeps its layout", async () => {
    const deep = stack("a", [stack("b", [stack("c", [frame({}, "deep")])])]);
    const grid = el("g", "ui-grid", { columns: 4, label: "Panels" }, [el("k", "ui-grid-cell", { key: "k", column: 1, row: 1, columns: 1, rows: 1 }, [frame({}, "cell")])]);
    const page = await mount(stack("r", [stack("m", [frame()]), deep, grid]));
    expect(page.querySelectorAll(".ui-frame-fill")).toHaveLength(3);
    expect(framed(page)).toBe(true);
    expect(growing()).toEqual(["r", "m"]);
    expect(filling()).toEqual(["f"]);
  });

  it("is not a frame with a height of its own: it keeps it, and its page stays as it was", async () => {
    const page = await mount(comfy(frame({ height: 46 })));
    expect(page.querySelector<HTMLIFrameElement>("iframe")?.style.blockSize).toBe("46rem");
    expect(page.querySelector(".ui-frame-fill")).toBeNull();
    expect(framed(page)).toBe(false);
  });

  it("is not a refused frame, nor one deeper (four stacks, a lent panel in a grid's cell)", async () => {
    let page = await mount(comfy(frame({ src: "https://elsewhere.example/" })));
    expect(page.querySelector("[data-frame-refused]")).not.toBeNull();
    expect(page.querySelector(".ui-frame-fill")).toBeNull();
    expect(framed(page)).toBe(false);
    page = await mount(stack("a", [stack("b", [stack("c", [stack("e", [frame()])])])]));
    expect(page.querySelector(".ui-frame-fill")).not.toBeNull();
    expect(framed(page)).toBe(false);
    page = await mount(stack("r", [el("g", "ui-grid", { columns: 4, label: "Panels" }, [el("c", "ui-grid-cell", { key: "c", column: 1, row: 1, columns: 1, rows: 1 }, [frame()])])]));
    expect(framed(page)).toBe(false);
  });
});
