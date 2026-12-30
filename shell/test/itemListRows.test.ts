// @vitest-environment jsdom
// What a dashboard panel's rows hold, drawn by the bridge. A `ui-item-list` row (RemoteData.tsx,
// dataLook.ts's ITEM_LIST): with a `label`, the label's line, the detail, then the row's children;
// without one the children are the row's name, so they take the first line after the icon and the
// detail comes under them. A `ui-checkbox` (ui/lib/fields.tsx): its label wraps, anywhere when a
// word is too long, and the whole shrinks in a `ui-row`, so the button beside it stays in view.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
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
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: (Wire | { id: string; kind: "text"; data: string })[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire["children"] = [], events: string[] = []): Wire => ({ id, kind: "element", tag, props, events, children });
const text = (id: string, data: string) => ({ id, kind: "text" as const, data });

async function draw(...nodes: Wire[]): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "git", pluginName: "Git", path: "views/panel.js", viewId: "panel", slot: "dashboard.panel", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: nodes.map((node, index) => ({ op: "insert", parent: "~", index, node })) });
  await flush();
  return host;
}

const classOf = (e: Element | null | undefined) => (e?.getAttribute("class") ?? "").split(" ");
const PARTS = ["ui-icon", "flex-wrap", "items-start", "items-center", "text-muted", "text-sm"];
/** What an element holds, in order: each child as the first class of PARTS it has, or its tag. */
const partsOf = (e: Element | null | undefined) => [...(e?.children ?? [])].map((c) => PARTS.find((p) => classOf(c).includes(p)) ?? c.tagName.toLowerCase());
const LEAD = "items-start"; // icon + children
const LINE = "items-center"; // icon + label
const EXTRAS = "flex-wrap"; // the row's children
const DETAIL = "text-muted";

/** A row's name as a panel sends it in the row's children (a text here, a link there), then a badge. */
const named = (id: string, name: string, state: string): Wire["children"] => [
  el(`${id}-a`, "ui-text", {}, [text(`${id}-at`, name)]),
  el(`${id}-b`, "ui-badge", { tone: "warning" }, [text(`${id}-bt`, state)]),
];
const row = (id: string, props: Record<string, unknown>, children: Wire["children"] = []) => el(id, "ui-list-item", { key: id, ...props }, children);

/** Draws one list of `rows` and answers the content of the row `key`: what its option holds. */
async function contentOf(rows: Wire[], key: string) {
  const host = await draw(el("il", "ui-item-list", { label: "Worktrees" }, rows));
  const options = [...host.querySelectorAll<HTMLElement>("[role=option]")];
  const option = options[rows.findIndex((r) => r.id === key)];
  if (!option) throw new Error(`row ${key} is not drawn`);
  return { option, content: option.firstElementChild };
}

describe("a ui-item-list among others in a pane", () => {
  it("lets the wheel go on to the pane that scrolls around it", async () => {
    const host = await draw(el("il", "ui-item-list", { label: "Worktrees" }, [el("a", "ui-list-item", { key: "a", label: "One" })]));
    expect(host.querySelector(".ui-item-list .ui-select-list")).not.toBeNull();
    expect(classOf(host.querySelector(".ui-item-list"))).toContain("[&_.ui-select-list]:overscroll-auto");
  });
});

describe("a ui-item-list row with no label", () => {
  it("draws the icon and the row's children on the first line, the detail under them", async () => {
    const { option, content } = await contentOf([row("wt", { icon: "folder", detail: "papote/fix-the-login-form" }, named("wt", "fix-the-login-form", "1 uncommitted"))], "wt");
    expect(partsOf(content)).toEqual([LEAD, DETAIL]);
    const lead = content?.firstElementChild;
    expect(partsOf(lead)).toEqual(["ui-icon", EXTRAS]);
    expect(lead?.lastElementChild?.textContent).toBe("fix-the-login-form1 uncommitted");
    // The name is read first, the muted line after it; the icon says nothing.
    expect(option.textContent).toBe("fix-the-login-form1 uncommittedpapote/fix-the-login-form");
    expect(lead?.firstElementChild?.getAttribute("aria-hidden")).toBe("true");
    expect(lead?.firstElementChild?.getAttribute("data-icon")).toBe("folder");
  });

  it("lets the children wrap and shrink beside an icon that keeps its size", async () => {
    const { content } = await contentOf([row("wt", { icon: "folder" }, named("wt", "a-very-long-name", "clean"))], "wt");
    const lead = content?.firstElementChild;
    expect(classOf(lead)).toEqual(expect.arrayContaining(["flex", "min-inline-0", "items-start"]));
    expect(classOf(lead?.firstElementChild)).toContain("flex-none");
    expect(classOf(lead?.lastElementChild)).toEqual(expect.arrayContaining(["flex", "flex-wrap", "min-inline-0"]));
  });

  it("draws the children before the detail when it has no icon either", async () => {
    const { option, content } = await contentOf([row("pr", { detail: "#12 · bob" }, named("pr", "Fix the login form", "passing"))], "pr");
    expect(partsOf(content)).toEqual([EXTRAS, DETAIL]);
    expect(option.textContent).toBe("Fix the login formpassing#12 · bob");
  });

  it("draws the children alone with no icon nor detail, and the icon alone with no children", async () => {
    const rows = [row("run", {}, named("run", "tick", "running")), row("bare", { icon: "folder" })];
    const run = await contentOf(rows, "run");
    expect(partsOf(run.content)).toEqual([EXTRAS]);
    const bare = [...document.querySelectorAll("[role=option]")][1]?.firstElementChild;
    expect(partsOf(bare)).toEqual([LEAD]);
    expect(partsOf(bare?.firstElementChild)).toEqual(["ui-icon"]);
  });

  it("dims the whole row", async () => {
    const { content } = await contentOf([row("old", { icon: "folder", detail: "gone", dim: true }, named("old", "old-branch", "merged"))], "old");
    expect(classOf(content)).toContain("opacity-60");
  });
});

describe("a ui-item-list row with a label", () => {
  it("keeps the label's line, then the detail, then the children", async () => {
    const { option, content } = await contentOf([row("c", { label: "Bump version to 0.2.0", detail: "Sébastien" }, named("c", "8e68f65", "13h ago"))], "c");
    expect(partsOf(content)).toEqual([LINE, DETAIL, EXTRAS]);
    expect(partsOf(content?.firstElementChild)).toEqual(["text-sm"]);
    expect(option.textContent).toBe("Bump version to 0.2.0Sébastien8e68f6513h ago");
  });

  it("keeps the icon before the label, on the label's line", async () => {
    const { content } = await contentOf([row("c", { label: "main", icon: "folder" }, named("c", "open", "ahead 1"))], "c");
    expect(partsOf(content)).toEqual([LINE, EXTRAS]);
    expect(partsOf(content?.firstElementChild)).toEqual(["ui-icon", "text-sm"]);
    expect(content?.firstElementChild?.textContent).toBe("main");
  });
});

describe("a ui-checkbox beside a button in a ui-row", () => {
  const LONG = "averyveryverylongwordwithoutanyspaceinittotestoverflowinthepanel";
  const todo = (props: Record<string, unknown>) => el("r", "ui-row", { justify: "between", align: "center" }, [
    el("c", "ui-checkbox", props, [], ["change"]),
    el("d", "ui-icon-button", { icon: "trash-2", label: "Delete" }, [], ["press"]),
  ]);

  it("wraps its label anywhere and can shrink, the box keeping its size on the first line", async () => {
    const host = await draw(todo({ label: LONG }));
    const box = host.querySelector<HTMLInputElement>('input[data-node="c"]');
    const label = box?.closest("label");
    expect(classOf(label)).toEqual(expect.arrayContaining(["ui-check", "inline-flex", "min-inline-0", "items-start"]));
    expect(classOf(label)).not.toContain("items-center");
    expect(classOf(box)).toEqual(expect.arrayContaining(["flex-none", "inline-[1rem]", "block-[1rem]", "mbs-[0.11rem]"]));
    // A fixed length: older WebKit webviews drop a declaration written in `lh`.
    expect(box?.className).not.toMatch(/\dlh\b/);
    const words = label?.querySelector("span");
    expect(words?.textContent).toBe(LONG);
    expect(classOf(words)).toEqual(expect.arrayContaining(["min-inline-0", "[overflow-wrap:anywhere]"]));
    // Still named by its words, and the button is drawn beside it.
    expect(label?.textContent).toBe(LONG);
    expect(host.querySelector('[data-node="r"] button[aria-label="Delete"]')).not.toBeNull();
  });

  it("keeps the framed look with a detail, the box on the label's line", async () => {
    const host = await draw(todo({ label: "Tests", detail: "Run them" }));
    const box = host.querySelector<HTMLInputElement>('input[data-node="c"]');
    expect(classOf(box)).toContain("mbs-[0.2rem]");
    expect(classOf(box)).not.toContain("flex-none");
    expect(classOf(box?.closest("label"))).toEqual(expect.arrayContaining(["ui-check", "grid"]));
    expect(classOf(box?.closest("label")?.querySelector(".ui-choice-text"))).toEqual(expect.arrayContaining(["min-inline-0", "[overflow-wrap:anywhere]"]));
  });
});
