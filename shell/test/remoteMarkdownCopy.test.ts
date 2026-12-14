// @vitest-environment jsdom
// A view's `ui-markdown` (RemoteMarkdown.tsx): its text is the plugin's, so a code block's copy
// button is a write of the plugin's, as a `ui-code-block`'s. It is drawn only while the plugin's
// grant, as the core serves it (`PluginView.host`), holds `clipboard.write`, and its press checks
// that grant again before it writes. The same holds for a plugin's text the shell draws itself
// (MarkdownView: a store page's About, a filler's details): no grant, or no plugin added, no button.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

interface World {
  worker: FakeWorker | null;
  snapshot: PluginsSnapshot | undefined;
}
const world = vi.hoisted((): World => ({ worker: null, snapshot: undefined }));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => world.worker ?? new FakeWorker(),
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");
const { useGrantCodeCopy } = await import("../src/ui/plugins/RemoteCopy");
const { MarkdownView } = await import("../src/ui/settings/MarkdownView");

function snapshot(host: PluginView["host"]): PluginsSnapshot {
  const added: PluginGrant = { plugin: "wiki", version: "1.0.0", permissions: { host } as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
  const view: PluginView = {
    id: "wiki", name: "Wiki", version: "1.0.0", description: "", added, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [{ id: "pages", title: "Wiki", view: "views/pages.js" }],
    status: [], cards: [], panes: [], commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host,
    ui: null, frames: {},
  };
  return { plugins: { wiki: view } };
}

const writeText = vi.fn<(text: string) => Promise<void>>();

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
beforeEach(() => {
  writeText.mockReset();
  writeText.mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  Reflect.deleteProperty(navigator, "clipboard");
});

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

const TEXT = "# Setup\n\n```sh\npnpm install\n```\n";

/** Draws a `ui-markdown` of the Wiki plugin, whose grant holds `host`. */
async function drawPage(host: PluginView["host"]): Promise<HTMLElement> {
  world.worker = new FakeWorker();
  world.snapshot = snapshot(host);
  const el = document.createElement("div");
  document.body.append(el);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "wiki", pluginName: "Wiki", path: "views/pages.js", viewId: "pages", slot: "shell.tab", context: {},
  }), el);
  await flush();
  world.worker.emit({ t: "mutations", records: [
    { op: "insert", parent: "~", index: 0, node: { id: "m", kind: "element", tag: "ui-markdown", props: { text: TEXT }, events: [], children: [] } },
  ] });
  await flush();
  return el;
}
const copyButton = (el: HTMLElement) => el.querySelector<HTMLButtonElement>("[data-md-code] button");
const press = (button: HTMLButtonElement | null) => { button?.dispatchEvent(new MouseEvent("click", { bubbles: true })); };

describe("a ui-markdown's code copy button", () => {
  it("is not drawn for a plugin whose grant lacks clipboard.write", async () => {
    const el = await drawPage([]);
    expect(el.querySelector("[data-md-code] > pre")?.textContent).toBe("pnpm install");
    expect(copyButton(el)).toBeNull();
    expect(el.querySelector("[data-md-code] output")).toBeNull();
  });

  it("is not drawn for a capability that is not the clipboard's", async () => {
    const el = await drawPage(["capture.window"]);
    expect(copyButton(el)).toBeNull();
  });

  it("is drawn with the grant, and its press writes the block's text", async () => {
    const el = await drawPage(["clipboard.write"]);
    expect(copyButton(el)?.getAttribute("aria-label")).toBe("Copy code");
    press(copyButton(el));
    await flush();
    expect(writeText.mock.calls).toEqual([["pnpm install"]]);
    expect(copyButton(el)?.getAttribute("aria-label")).toBe("Copied");
  });

  it("writes nothing once the grant was taken back, and says on the button that it did not copy", async () => {
    const el = await drawPage(["clipboard.write"]);
    const button = copyButton(el);
    // The mocked snapshot is not reactive: the button stays drawn, as in the instant before a revoke takes it away.
    world.snapshot = snapshot([]);
    press(button);
    await flush();
    expect(writeText).not.toHaveBeenCalled();
    expect(button?.getAttribute("aria-label")).toBe("Copy code");
    expect(button?.title).toBe("Could not copy: the clipboard refused it.");
  });
});

/** Draws the Wiki plugin's Markdown as the shell's own pages do; `grant`: whether it copies through the plugin's grant. */
async function drawView(snap: PluginsSnapshot, grant = true): Promise<HTMLElement> {
  world.snapshot = snap;
  const el = document.createElement("div");
  document.body.append(el);
  dispose = render(() => {
    const copy = useGrantCodeCopy(() => ({ workspace: "w", plugin: "wiki" }));
    return createComponent(MarkdownView, { text: TEXT, plugin: "wiki", get copyCode() { return grant ? copy() : undefined; } });
  }, el);
  await flush();
  return el;
}

describe("a plugin's Markdown the shell draws (MarkdownView)", () => {
  it("has a copy button only through the plugin's grant, and its press writes", async () => {
    const el = await drawView(snapshot(["clipboard.write"]));
    expect(copyButton(el)?.getAttribute("aria-label")).toBe("Copy code");
    press(copyButton(el));
    await flush();
    expect(writeText.mock.calls).toEqual([["pnpm install"]]);
  });

  it("has none for a plugin whose grant lacks clipboard.write", async () => {
    const el = await drawView(snapshot([]));
    expect(el.querySelector("[data-md-code] > pre")?.textContent).toBe("pnpm install");
    expect(copyButton(el)).toBeNull();
  });

  it("has none for a plugin not added in the workspace (a store page before Add)", async () => {
    const el = await drawView({ plugins: {} });
    expect(el.querySelector("[data-md-code] > pre")?.textContent).toBe("pnpm install");
    expect(copyButton(el)).toBeNull();
  });

  it("has none where its caller gives no write, whatever the grant (a hover card, an end summary)", async () => {
    const el = await drawView(snapshot(["clipboard.write"]), false);
    expect(el.querySelector("[data-md-code] > pre")?.textContent).toBe("pnpm install");
    expect(copyButton(el)).toBeNull();
  });
});
