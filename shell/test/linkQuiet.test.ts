// @vitest-environment jsdom
// A quiet `ui-link` (`emphasis: "low"`) and a cut one (`truncate`): ui/lib/Link.tsx and the view's
// bridge (RemoteControls.tsx). Without either prop a link keeps its accent colour and underline.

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
  it("keeps the accent and the underline when no emphasis is asked", () => {
    expect(linkLook(undefined, undefined, undefined)).toBe("ui-link underline underline-offset-2 text-accent-text");
    expect(linkLook("danger", "high", false)).toBe("ui-link underline underline-offset-2 text-bad-text");
  });

  it("is muted with no underline at rest when quiet, the text's colour and underline on hover and focus", () => {
    const quiet = linkLook(undefined, "low", undefined).split(" ");
    expect(quiet).toEqual(expect.arrayContaining(["text-muted", "no-underline", "hover:underline", "focus-visible:underline", "hover:text-text", "focus-visible:text-text"]));
    expect(quiet).not.toContain("underline");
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
    expect(classOf(a)).toEqual(expect.arrayContaining(["underline", "text-accent-text"]));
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
