// @vitest-environment jsdom
// `ui-frame` in a worker view (RemoteFrame.tsx): a granted origin draws the iframe, any other `src`
// draws a refusal line in its place and tells the view with an `error` of code `bad-frame`.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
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

function snapshot(embed: string[]): PluginsSnapshot {
  const added: PluginGrant = { plugin: "grafana", version: "1.0.0", permissions: { embed } as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
  const view: PluginView = {
    id: "grafana", name: "Grafana", version: "1.0.0", description: "", added, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [{ id: "board", title: "Board", view: "views/board.js" }],
    status: [], cards: [], panes: [], commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [],
    ui: null, frames: { "https://grafana.example.com": { allow: ["fullscreen"] } },
  };
  return { plugins: { grafana: view } };
}

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

async function drawFrame(src: string): Promise<{ host: HTMLElement; worker: FakeWorker }> {
  const worker = new FakeWorker();
  world.worker = worker;
  world.snapshot = snapshot(["https://grafana.example.com"]);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "grafana", pluginName: "Grafana", path: "views/board.js", viewId: "board", slot: "shell.tab", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: [
    { op: "insert", parent: "~", index: 0, node: { id: "f", kind: "element", tag: "ui-frame", props: { src, title: "Dashboard", allow: ["fullscreen"] }, events: [], children: [] } },
  ] });
  await flush();
  return { host, worker };
}

describe("ui-frame", () => {
  it("draws a granted origin's page, sandboxed for a plugin that is not power", async () => {
    const { host, worker } = await drawFrame("https://grafana.example.com/d/1");
    const frame = host.querySelector("iframe");
    expect(frame?.getAttribute("src")).toBe("https://grafana.example.com/d/1");
    expect(frame?.getAttribute("sandbox")).toBe("allow-scripts allow-forms allow-popups allow-same-origin");
    expect(frame?.getAttribute("allow")).toBe("fullscreen");
    expect(worker.posted.some((m) => (m as { t: string }).t === "error")).toBe(false);
  });

  it("draws a refusal line for an origin not granted, and tells the view bad-frame", async () => {
    const { host, worker } = await drawFrame("https://evil.example/");
    expect(host.querySelector("iframe")).toBeNull();
    expect(host.querySelector("[data-frame-refused]")?.textContent).toContain("not granted");
    expect(worker.posted).toContainEqual(expect.objectContaining({ t: "error", code: "bad-frame", node: "f" }));
  });

  // The window's policy refusing a granted origin (frameWatch.ts): the browser tells the document.
  const blocked = (blockedURI: string) =>
    Object.assign(new Event("securitypolicyviolation"), { effectiveDirective: "frame-src", violatedDirective: "frame-src", blockedURI });

  it("draws a refusal line in place of a granted page the content security policy blocks", async () => {
    const { host } = await drawFrame("https://grafana.example.com/d/1");
    expect(host.querySelector("[data-frame-refused]")).toBeNull();
    document.dispatchEvent(blocked("https://grafana.example.com"));
    const line = host.querySelector<HTMLElement>(".ui-frame-box > [data-frame-refused]");
    expect(line?.getAttribute("role")).toBe("alert");
    expect(line?.textContent).toBe("This frame was not shown. Blocked by the content security policy (frame-src): https://grafana.example.com");
    expect(host.querySelector<HTMLIFrameElement>("iframe")?.style.display).toBe("none");
  });

  it("stops listening to the document when the view goes", async () => {
    const remove = vi.spyOn(document, "removeEventListener");
    await drawFrame("https://grafana.example.com/d/1");
    dispose?.();
    dispose = undefined;
    expect(remove).toHaveBeenCalledWith("securitypolicyviolation", expect.any(Function));
    remove.mockRestore();
  });
});
