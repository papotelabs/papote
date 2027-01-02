// @vitest-environment jsdom
// A quiet `ui-link` (`emphasis: "low"`) and a cut one (`truncate`): ui/lib/Link.tsx and the view's
// bridge (RemoteControls.tsx). Without either prop a link is in its text's colour over the soft
// underline (ui/lib/linkLook.ts).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import type { TreeNode } from "../src/plugins/tree";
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
const { textUnder } = await import("../src/ui/plugins/RemoteControls");
const { linkLook } = await import("../src/ui/lib/Link");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
const classOf = (a: Element | null) => (a?.getAttribute("class") ?? "").split(" ");

function link(id: string, props: Record<string, unknown>, text: string) {
  return { id, kind: "element", tag: "ui-link", props: { href: "https://status.example.com/i/1", ...props }, events: [], children: [{ id: `${id}-t`, kind: "text", data: text }] };
}

async function draw(nodes: unknown[]): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "claude", pluginName: "Claude", path: "views/panel.js", viewId: "panel", slot: "dashboard.panel", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: nodes.map((node, index) => ({ op: "insert", parent: "~", index, node })) });
  await flush();
  return host;
}

describe("linkLook", () => {
  it("is in the text's colour over the soft underline when no emphasis is asked; danger keeps its colour", () => {
    expect(linkLook(undefined, undefined, undefined)).toBe(
      "ui-link ui-text-link underline decoration-1 underline-offset-3 text-[inherit] decoration-link-line hover:decoration-current focus-visible:decoration-current",
    );
    expect(linkLook("danger", "high", false)).toBe("ui-link ui-text-link underline decoration-1 underline-offset-3 text-bad-text decoration-current");
  });

  it("is muted with no underline at rest when quiet, the text's colour and underline on hover and focus", () => {
    const quiet = linkLook(undefined, "low", undefined).split(" ");
    expect(quiet).toEqual(expect.arrayContaining(["text-muted", "no-underline", "hover:underline", "focus-visible:underline", "hover:text-text", "focus-visible:text-text"]));
    expect(quiet).not.toContain("underline");
    // Not a row's title: a row leaves a quiet link as it is (linkLook.ts's ROW_LINKS).
    expect(quiet).not.toContain("ui-text-link");
    expect(linkLook("danger", "low", undefined).split(" ")).toEqual(expect.arrayContaining(["text-bad-text", "no-underline"]));
  });

  it("cuts on one line with an ellipsis when asked", () => {
    expect(linkLook(undefined, undefined, true).split(" ")).toEqual(expect.arrayContaining(["truncate", "inline-block", "max-inline-full"]));
    expect(linkLook(undefined, "low", false).split(" ")).not.toContain("truncate");
  });
});

describe("textUnder", () => {
  it("joins the text of the nodes and of what they hold, skipping a missing one", () => {
    const nodes: Record<string, TreeNode | undefined> = {
      a: { id: "a", kind: "text", data: "Elevated " },
      b: { id: "b", kind: "element", tag: "ui-code", props: {}, events: [], children: ["c", "gone"] },
      c: { id: "c", kind: "text", data: "errors" },
    };
    expect(textUnder(nodes, ["a", "b"])).toBe("Elevated errors");
    expect(textUnder(nodes, [])).toBe("");
  });
});

describe("a view's ui-link", () => {
  it("draws the default link as before, with no title of its own", async () => {
    const host = await draw([link("plain", {}, "status.claude.com")]);
    const a = host.querySelector('[data-node="plain"]');
    expect(a?.tagName).toBe("A");
    expect(classOf(a)).toEqual(expect.arrayContaining(["ui-text-link", "underline", "text-[inherit]", "decoration-link-line"]));
    expect(classOf(a)).not.toContain("truncate");
    expect(a?.getAttribute("title")).toBe("https://status.example.com/i/1");
  });

  it("draws a quiet, cut link with its whole text as tooltip and accessible name", async () => {
    const title = "Elevated errors on Claude Opus for some requests in the EU region";
    const host = await draw([link("quiet", { emphasis: "low", truncate: true }, title)]);
    const a = host.querySelector('[data-node="quiet"]');
    expect(classOf(a)).toEqual(expect.arrayContaining(["text-muted", "no-underline", "truncate"]));
    expect(classOf(a)).not.toContain("underline");
    expect(a?.getAttribute("title")).toBe(`${title} · https://status.example.com/i/1`);
    expect(a?.textContent).toContain(title);
  });

  it("keeps the one line on a link it cannot follow", async () => {
    const host = await draw([link("odd", { truncate: "true" }, "somewhere")].map((n) => ({ ...n, props: { ...n.props, href: "not a link" } })));
    const span = host.querySelector('[data-link-state="unresolved"]');
    expect(classOf(span)).toContain("truncate");
  });
});

/** The underline rules a row draws its links with (ROW_LINKS), each naming the link under the row. */
const ROW_RULES = ["[&_.ui-text-link]:font-medium", "[&_.ui-text-link]:no-underline", "[&:hover_.ui-text-link]:underline", "[&_.ui-text-link:focus-visible]:underline"];

describe("a link that is a row's title", () => {
  it("is drawn by an item list's row: heavier, underlined only when the row is hovered or the link focused", async () => {
    const row = { id: "row", kind: "element", tag: "ui-list-item", props: { key: "c_1", icon: "bot" }, events: [], children: [link("title", {}, "Fix the build")] };
    const host = await draw([{ id: "list", kind: "element", tag: "ui-item-list", props: { label: "Working now" }, events: [], children: [row] }]);
    const a = host.querySelector('[data-node="title"]');
    expect(classOf(a)).toContain("ui-text-link");
    expect(classOf(a?.closest(".ui-select-item") ?? null)).toEqual(expect.arrayContaining(ROW_RULES));
  });

  it("is drawn by a table's row the same way", async () => {
    const tr = { id: "tr", kind: "element", tag: "ui-table-row", props: { key: "r1" }, events: [], children: [link("cell", {}, "main.rs")] };
    const host = await draw([{ id: "table", kind: "element", tag: "ui-table", props: { label: "Files", columns: [{ label: "Name" }] }, events: [], children: [tr] }]);
    const a = host.querySelector('[data-node="cell"]');
    expect(classOf(a)).toContain("ui-text-link");
    expect(classOf(a?.closest("tr") ?? null)).toEqual(expect.arrayContaining(["ui-table-row", ...ROW_RULES]));
  });
});
