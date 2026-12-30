// @vitest-environment jsdom
// The page header family (ui/lib/nav/PageHeader.tsx, pageHeaderModel.ts, the toolbar's size in
// navModel.ts): what a view's props become, when the header folds, the tree's rules for
// `ui-page-meta`, and a header drawn by the bridge (ui/plugins/RemoteNav.tsx) with its title, meta
// line, controls (a select with its label inline) and actions.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { ViewTree } from "../src/plugins/tree";
import { toolbarSize } from "../src/ui/lib/nav/navModel";
import { BADGE_MAX, headerFolds, middleSplit, pageBadgeOf, truncateOf } from "../src/ui/lib/nav/pageHeaderModel";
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

const events = () => worker.posted.flatMap((m) => {
  const e = m as { t: string; name?: string; payload?: unknown };
  return e.t === "event" ? [{ name: e.name, payload: e.payload }] : [];
});
const need = <T extends Element>(found: T | null, what: string): T => {
  if (!found) throw new Error(`no ${what}`);
  return found;
};

describe("middleSplit", () => {
  it("keeps a path's last step and the separator before it", () => {
    expect(middleSplit(".papote/wiki/project/todo.md")).toEqual({ head: ".papote/wiki/project", tail: "/todo.md" });
    expect(middleSplit("C:\\src\\main.rs")).toEqual({ head: "C:\\src", tail: "\\main.rs" });
  });
  it("keeps the last third of other text, at most 24 characters, never half a character", () => {
    expect(middleSplit("abcdefghi")).toEqual({ head: "abcdef", tail: "ghi" });
    expect(middleSplit("x".repeat(120)).tail).toHaveLength(24);
    // A separator only at the start is no path: the last third of 5 characters is 2.
    expect(middleSplit("/root")).toEqual({ head: "/ro", tail: "ot" });
    expect(middleSplit("ab😀😀😀😀")).toEqual({ head: "ab😀😀", tail: "😀😀" });
    expect(middleSplit("")).toEqual({ head: "", tail: "" });
  });
  it("keeps the spaces where the parts meet, as no-break spaces, so neither box drops them", () => {
    // "Whole instructions sent Dec 20, 2026": 36 characters, the last 12 kept, the space before them.
    expect(middleSplit("Whole instructions sent Dec 20, 2026")).toEqual({ head: "Whole instructions sent ", tail: "Dec 20, 2026" });
    expect(middleSplit("abcdef  ghi")).toEqual({ head: "abcdef ", tail: " ghi" });
    expect(middleSplit("abcde   fg")).toEqual({ head: "abcde ", tail: "  fg" });
    expect(middleSplit("My Docs /a b.md")).toEqual({ head: "My Docs ", tail: "/a b.md" });
  });
  it("makes only the spaces at the cut no-break, all of them, and no other white space", () => {
    expect(middleSplit("   ")).toEqual({ head: "\u00a0\u00a0", tail: "\u00a0" });
    expect(middleSplit("abcde \t cdef")).toEqual({ head: "abcde \t\u00a0", tail: "cdef" });
    expect(middleSplit("abcd\u3000\u3000ef")).toEqual({ head: "abcd\u3000", tail: "\u3000ef" });
    expect(middleSplit("a b c d e f")).toEqual({ head: "a b c d", tail: "\u00a0e f" });
    const long = middleSplit(`${" ".repeat(100_000)}x`);
    expect(long.head).toBe("\u00a0".repeat(100_001 - 24));
    expect(long.tail).toBe(`${"\u00a0".repeat(23)}x`);
  });
});

describe("headerFolds", () => {
  it("folds only when the whole title and each part at its least, gaps between, do not fit", () => {
    // 200 + 12 + 150 + 12 + 40 = 414.
    expect(headerFolds(200, [150, 40], 12, 414)).toBe(false);
    expect(headerFolds(200, [150, 40], 12, 413)).toBe(true);
  });
  it("leaves out parts that are not drawn, and never folds unmeasured", () => {
    expect(headerFolds(200, [0, 40], 12, 252)).toBe(false);
    expect(headerFolds(5000, [100], 12, Number.POSITIVE_INFINITY)).toBe(false);
    expect(headerFolds(5000, [100], 12, 0)).toBe(false);
  });
});

describe("toolbarSize", () => {
  const item = (show: "always" | "auto" | "menu", width = 40) => ({ show, width });
  it("wants every entry but the menu's, and can do with the ones that never fold and the ⋯ button", () => {
    // full: 40 + 4 + 40 + 4 + 40 = 128; least: 40 + 4 + 30 = 74; each one px more.
    expect(toolbarSize([item("auto"), item("auto"), item("always")], 30, 4)).toEqual({ full: 129, least: 75 });
  });
  it("counts the ⋯ button in full when an entry is always in the menu, and not in least when nothing folds", () => {
    expect(toolbarSize([item("always"), item("menu")], 30, 4)).toEqual({ full: 75, least: 75 });
    expect(toolbarSize([item("always"), item("always")], 30, 4)).toEqual({ full: 85, least: 85 });
    expect(toolbarSize([], 30, 4)).toEqual({ full: 0, least: 0 });
  });
});

describe("what a header reads from its props", () => {
  it("takes a badge with a non-blank label, cut, and a known tone", () => {
    expect(pageBadgeOf({ label: "M", tone: "warning" })).toEqual({ label: "M", tone: "warning" });
    expect(pageBadgeOf({ label: "A", tone: "pink" })).toEqual({ label: "A", tone: "neutral" });
    expect(pageBadgeOf({ label: "x".repeat(40) })?.label).toHaveLength(BADGE_MAX);
    expect(pageBadgeOf({ label: "  " })).toBeUndefined();
    expect(pageBadgeOf("M")).toBeUndefined();
    expect(pageBadgeOf(["M"])).toBeUndefined();
  });
  it("cuts the title at its end unless asked for the middle", () => {
    expect(truncateOf("middle")).toBe("middle");
    expect(truncateOf("start")).toBe("end");
    expect(truncateOf(undefined)).toBe("end");
  });
});

describe("the tree's rules", () => {
  const insert = (node: unknown, index = 0) => ({ op: "insert", parent: "~", index, node });
  it("takes one meta line in a header, and none anywhere else", () => {
    const tree = new ViewTree();
    const header = el("h", "ui-page-header", { title: "T" }, [el("m", "ui-page-meta"), el("t", "ui-page-toolbar", { label: "A" })]);
    expect(tree.apply([insert(header)])).toEqual([]);
    expect(tree.apply([{ op: "insert", parent: "h", index: 0, node: el("m2", "ui-page-meta") }])[0]?.code).toBe("bad-node");
    expect(tree.apply([insert(el("m3", "ui-page-meta"), 1)])[0]?.code).toBe("bad-node");
  });
  it("refuses a prop it does not know", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("h", "ui-page-header", { title: "T", size: "large" }))])[0]?.code).toBe("bad-prop");
  });
});

describe("a page header drawn", () => {
  const gitHeader = () =>
    el("h", "ui-page-header", { title: ".papote/wiki/project/todo.md", truncate: "middle", icon: "file", badge: { label: "M", tone: "warning" }, meta: "Modified" }, [
      el("meta", "ui-page-meta", {}, [el("add", "ui-text", { tone: "success" }, [text("addT", "+28")]), el("del", "ui-text", { tone: "danger" }, [text("delT", "−29")])]),
      el("tb", "ui-page-toolbar", {
        label: "File actions",
        overflowLabel: "More actions",
        items: [{ key: "editor", label: "Open in editor", icon: "file-pen", show: "auto" }, { key: "refresh", label: "Refresh", icon: "refresh-cw", iconOnly: true }],
      }, [
        el("seg", "ui-segmented", { label: "Layout", value: "split", options: [{ value: "inline", label: "Unified" }, { value: "split", label: "Split" }] }),
        el("ws", "ui-select", { label: "Whitespace", value: "all", options: [{ value: "all", label: "Show all" }, { value: "none", label: "Ignore all" }] }),
      ], ["press"]),
    ]);

  it("is a group named by its title, a level-2 heading in a tab, cut in the middle but whole for a screen reader", async () => {
    const host = await mount(gitHeader());
    const header = need(host.querySelector<HTMLElement>("header.ui-page-header"), "header");
    const h2 = need(header.querySelector("h2"), "heading");
    expect(header.getAttribute("role")).toBe("group");
    expect(header.getAttribute("aria-labelledby")).toBe(h2.id);
    expect(h2.getAttribute("title")).toBe(".papote/wiki/project/todo.md");
    expect(h2.querySelector(".sr-only")?.textContent).toBe(".papote/wiki/project/todo.md");
    expect([...h2.querySelectorAll("[aria-hidden=true]")].map((s) => s.textContent)).toEqual([".papote/wiki/project", "/todo.md"]);
    expect(header.querySelector(".ui-page-header-title .ui-badge")?.textContent).toBe("M");
  });

  it("draws the meta line under the title: its text, then its nodes, in their tones", async () => {
    const host = await mount(gitHeader());
    const meta = need(host.querySelector(".ui-page-meta"), "meta line");
    expect(meta.textContent).toBe("Modified+28−29");
    expect(meta.querySelector("[data-tone=success]")?.textContent).toBe("+28");
    // The meta node's own children are the line's; it is not drawn on the title row.
    expect(host.querySelector(".ui-page-toolbar .ui-page-meta")).toBeNull();
  });

  it("draws the controls at the start with the select's label inline, and the actions as a toolbar that sends press", async () => {
    const host = await mount(gitHeader());
    const controls = need(host.querySelector(".ui-page-toolbar-controls"), "controls");
    expect(controls.querySelector(".ui-segmented")).not.toBeNull();
    const select = need(controls.querySelector<HTMLSelectElement>("select.ui-select-inline"), "inline select");
    expect(select.getAttribute("aria-label")).toBe("Whitespace");
    expect(select.closest(".ui-field-inline")?.querySelector(".ui-field-label")?.textContent).toBe("Whitespace:");
    const actions = need(host.querySelector<HTMLElement>(".ui-page-toolbar-actions"), "actions");
    expect(actions.getAttribute("role")).toBe("toolbar");
    expect(actions.getAttribute("aria-label")).toBe("File actions");
    need(actions.querySelector<HTMLButtonElement>("[data-live] [data-key=editor]"), "editor action").click();
    await flush();
    expect(events()).toContainEqual({ name: "press", payload: { key: "editor" } });
  });

  it("lets a nowrap toolbar's title give way: it takes what the controls leave, and the header never folds", async () => {
    const plain = need((await mount(el("h", "ui-page-header", { title: "T" }, [el("tb", "ui-page-toolbar", { label: "A", items: [] }, [el("b", "ui-icon-button", { icon: "refresh-cw", label: "R" })])]))).querySelector(".ui-page-header-title"), "title");
    expect(plain.className).toContain("flex-[1_1_auto]");
    dispose?.(); dispose = undefined; document.body.innerHTML = "";
    const pinned = need((await mount(el("h", "ui-page-header", { title: "T" }, [el("tb", "ui-page-toolbar", { label: "A", items: [], nowrap: true }, [el("b", "ui-icon-button", { icon: "refresh-cw", label: "R" })])]))).querySelector(".ui-page-header-title"), "title");
    expect(pinned.className).toContain("flex-[1_1_0%]");
  });

  it("cuts a plain title at its end, has no meta line without meta, and leaves a select outside a toolbar stacked", async () => {
    const host = await mount(
      el("h", "ui-page-header", { title: "Dashboard" }, [el("tb", "ui-page-toolbar", { label: "Actions" }, [el("c", "ui-chip", { label: "Layout: Default", caret: true })])]),
      el("s", "ui-select", { label: "Outside", options: [{ value: "a", label: "A" }] }),
    );
    const h2 = need(host.querySelector("h2.ui-page-title"), "heading");
    expect(h2.className).toContain("truncate");
    expect(h2.textContent).toBe("Dashboard");
    expect(host.querySelector(".ui-page-meta")).toBeNull();
    // No items: no actions toolbar.
    expect(host.querySelector(".ui-page-toolbar-actions")).toBeNull();
    expect(host.querySelector(".ui-page-toolbar-controls .ui-chip")).not.toBeNull();
    const outside = need(host.querySelector<HTMLSelectElement>("[data-node=s]"), "outside select");
    expect(outside.classList.contains("ui-select-inline")).toBe(false);
    expect(outside.closest(".ui-field")?.querySelector(".ui-field-label")?.textContent).toBe("Outside");
  });

  it("draws tabs in a toolbar as a segmented row, through the toolbar's rules, leaving the strip's own classes", async () => {
    const tab = (key: string, current = false) => el(key, "ui-tab", { key, label: key, current });
    const host = await mount(
      el("h", "ui-page-header", { title: "Dashboard" }, [el("tb", "ui-page-toolbar", { label: "Actions" }, [el("ts", "ui-tabs", { label: "Dashboards" }, [tab("a", true), tab("b")])])]),
      el("other", "ui-tabs", { label: "Editor" }, [tab("x", true)]),
    );
    const bar = need(host.querySelector<HTMLElement>("[data-node=tb]"), "toolbar");
    for (const rule of ["[&_.ui-tabs]:border", "[&_.ui-tabs]:bg-transparent", "[&_.ui-tab[data-current]]:bg-accent", "[&_.ui-tab[data-current]]:shadow-none"]) {
      expect(bar.classList.contains(rule)).toBe(true);
    }
    const strip = need(bar.querySelector<HTMLElement>(".ui-page-toolbar-controls [role=tablist]"), "tab strip");
    expect(strip.getAttribute("aria-label")).toBe("Dashboards");
    expect(strip.querySelector("[aria-selected=true]")?.textContent).toBe("a");
    // The strip elsewhere is under no toolbar: its editor look stays.
    const other = need(host.querySelector<HTMLElement>("[data-node=other]"), "editor strip");
    expect(other.closest(".ui-page-toolbar")).toBeNull();
    expect(other.classList.contains("bg-surface-2")).toBe(true);
  });

  it("stands alone as a row of its own outside a header", async () => {
    const host = await mount(el("tb", "ui-page-toolbar", { label: "Actions", items: [{ key: "a", label: "A" }] }, [el("b", "ui-button", {}, [text("bt", "B")])]));
    const bar = need(host.querySelector<HTMLElement>("[data-node=tb]"), "toolbar");
    expect(bar.classList.contains("contents")).toBe(false);
    expect(bar.classList.contains("flex")).toBe(true);
    expect(bar.querySelector(".ui-page-toolbar-actions [data-key=a]")).not.toBeNull();
  });
});
