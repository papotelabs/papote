// @vitest-environment jsdom
// A power plugin's page view (plugins/pageRuntime.ts): its module mounted into a host of its own,
// told of its context and surroundings, cleaned up at dispose, and failed (with the reason the slot
// shows beside Reload) when it throws, rejects, or an error of its own reaches the window.

import type { PageContext, PageModule } from "@papote/plugin/page";
import { describe, expect, it, vi } from "vitest";
import { PageRuntime, type PageDeps, type WindowError } from "../src/plugins/pageRuntime";

const URL_OF_MODULE = "blob:papote/0f1e";

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

/** A runtime over `mod`, with the window's errors in the test's hands. */
function setup(mod: unknown, over: Partial<PageDeps> = {}, shadow = true) {
  let report: (e: WindowError) => void = () => undefined;
  const revoked: string[] = [];
  const deps: PageDeps = {
    load: () => Promise.resolve("export function mount() {}"),
    moduleUrl: () => URL_OF_MODULE,
    revokeUrl: (url) => { revoked.push(url); },
    importModule: () => Promise.resolve(mod),
    call: () => Promise.resolve(null),
    plugin: "board",
    workspace: "dev",
    listenErrors: (fn) => { report = fn; return () => { report = () => undefined; }; },
    warn: () => undefined,
    ...over,
  };
  const rt = new PageRuntime(deps, { slot: "shell.tab", context: { tab: "board" }, shadow, path: "views/board.js" });
  document.body.append(rt.host);
  return { rt, revoked, windowError: (e: WindowError) => { report(e); } };
}

describe("a page view", () => {
  it("is mounted into an open shadow root of its host, with its context", async () => {
    let got: { root: ShadowRoot | HTMLElement; ctx: PageContext } | null = null;
    const mod: PageModule = {
      mount: (root, ctx) => {
        got = { root, ctx };
        root.append(Object.assign(document.createElement("p"), { textContent: "board" }));
      },
    };
    const { rt } = setup(mod);
    await rt.start();
    expect(rt.state()).toEqual({ kind: "running", drawn: true });
    expect(rt.host.tagName.toLowerCase()).toBe("papote-view");
    expect(rt.host.dataset).toMatchObject({ plugin: "board", view: "views/board.js" });
    expect(rt.host.shadowRoot?.textContent).toBe("board");
    expect(got).not.toBeNull();
    const { ctx } = got as unknown as { ctx: PageContext };
    expect(ctx).toMatchObject({ api: 1, slot: "shell.tab", context: { tab: "board" }, workspace: "dev", plugin: "board", size: "regular", locale: "en" });
  });

  it("draws into the host itself with shadow: false", async () => {
    const { rt } = setup({ mount: (root: HTMLElement) => { root.textContent = "light"; } }, {}, false);
    await rt.start();
    expect(rt.host.shadowRoot).toBeNull();
    expect(rt.host.textContent).toBe("light");
  });

  it("hears a new context, environment, visibility and the backend's events", async () => {
    const heard: unknown[] = [];
    let ctx: PageContext | null = null;
    const { rt } = setup({
      mount: (_root: HTMLElement, c: PageContext) => {
        ctx = c;
        c.on("context", (v) => heard.push(["context", v]));
        c.on("environment", (v) => heard.push(["environment", v]));
        c.on("hidden", () => heard.push(["hidden"]));
        c.on("visible", () => heard.push(["visible"]));
        c.on("event", (v) => heard.push(["event", v]));
      },
    });
    await rt.start();
    rt.setContext({ tab: "board" });
    rt.setContext({ tab: "board", path: ["a"] });
    rt.setEnvironment({ size: "wide" });
    rt.setVisible(false);
    rt.setVisible(true);
    rt.viewEvent("changed", { n: 1 });
    expect(heard).toEqual([
      ["context", { tab: "board", path: ["a"] }],
      ["environment", { size: "wide", theme: { mode: "light", tokens: {} }, locale: "en", worktree: null }],
      ["hidden"],
      ["visible"],
      ["event", { name: "changed", data: { n: 1 } }],
    ]);
    expect((ctx as unknown as PageContext).context).toEqual({ tab: "board", path: ["a"] });
    expect((ctx as unknown as PageContext).size).toBe("wide");
    rt.setEnvironment({ worktree: "fix-runner" });
    expect(heard.at(-1)).toEqual(["environment", { size: "wide", theme: { mode: "light", tokens: {} }, locale: "en", worktree: "fix-runner" }]);
    expect((ctx as unknown as PageContext).worktree).toBe("fix-runner");
  });

  it("runs its cleanup, aborts its signal and removes its host at dispose", async () => {
    const cleanup = vi.fn();
    let signal: AbortSignal | null = null;
    const { rt, revoked } = setup({ mount: (_r: HTMLElement, ctx: PageContext) => { signal = ctx.signal; return Promise.resolve(cleanup); } });
    await rt.start();
    expect(rt.host.isConnected).toBe(true);
    rt.dispose();
    expect(cleanup).toHaveBeenCalledTimes(1);
    expect((signal as unknown as AbortSignal).aborted).toBe(true);
    expect(rt.host.isConnected).toBe(false);
    expect(revoked).toEqual([URL_OF_MODULE]);
    rt.dispose();
    expect(cleanup).toHaveBeenCalledTimes(1);
  });

  it("fails when mount throws, or its promise rejects", async () => {
    const thrown = setup({ mount: () => { throw new Error("no canvas"); } });
    await thrown.rt.start();
    expect(thrown.rt.state()).toEqual({ kind: "failed", reason: "The view failed: no canvas" });
    expect(thrown.rt.host.isConnected).toBe(false);
    const rejected = setup({ mount: () => Promise.reject(new Error("late")) });
    await rejected.rt.start();
    expect(rejected.rt.state()).toEqual({ kind: "failed", reason: "The view failed: late" });
  });

  it("fails when its module has no mount", async () => {
    const { rt } = setup({ draw: () => undefined });
    await rt.start();
    expect(rt.state()).toMatchObject({ kind: "failed", reason: expect.stringContaining("no mount function") as unknown });
  });

  it("fails when one of its callbacks throws, and runs its cleanup", async () => {
    const cleanup = vi.fn();
    const { rt } = setup({ mount: (_r: HTMLElement, ctx: PageContext) => { ctx.on("context", () => { throw new Error("bad context"); }); return cleanup; } });
    await rt.start();
    rt.setContext({ tab: "other" });
    expect(rt.state()).toEqual({ kind: "failed", reason: "The view failed: bad context" });
    expect(cleanup).toHaveBeenCalledTimes(1);
  });

  it("fails on a window error naming its module's URL, and ignores the others", async () => {
    const { rt, windowError } = setup({ mount: () => undefined });
    await rt.start();
    windowError({ message: "someone else's", filename: "http://localhost/src/main.tsx", stack: "at main.tsx:1" });
    windowError({ message: "a rejection elsewhere" });
    expect(rt.state().kind).toBe("running");
    windowError({ message: "x is undefined", stack: `TypeError: x is undefined\n    at draw (${URL_OF_MODULE}:12:3)` });
    expect(rt.state()).toEqual({ kind: "failed", reason: "The view failed: x is undefined" });
  });

  it("fails on an error event whose file is its module", async () => {
    const { rt, windowError } = setup({ mount: () => undefined });
    await rt.start();
    windowError({ message: "boom", filename: URL_OF_MODULE });
    expect(rt.state()).toEqual({ kind: "failed", reason: "The view failed: boom" });
  });

  it("checks its navigate as a worker view's", async () => {
    const navigate = vi.fn();
    const warn = vi.fn();
    let ctx: PageContext | null = null;
    const { rt } = setup({ mount: (_r: HTMLElement, c: PageContext) => { ctx = c; } }, { navigate, warn });
    await rt.start();
    const c = ctx as unknown as PageContext;
    c.navigate("papote:files/a.rs");
    c.navigate("https://evil.example/");
    c.navigate({ path: [".."] });
    expect(navigate).toHaveBeenCalledTimes(1);
    expect(navigate).toHaveBeenCalledWith(expect.objectContaining({ t: "navigate", route: "/w/dev/files/a.rs" }));
    expect(warn).toHaveBeenCalledTimes(2);
  });

  it("does not mount a view disposed while it loaded", async () => {
    const mount = vi.fn();
    let resolve: (s: string) => void = () => undefined;
    const { rt } = setup({ mount }, { load: () => new Promise((r) => { resolve = r; }) });
    const started = rt.start();
    rt.dispose();
    resolve("x");
    await started;
    await flush();
    expect(mount).not.toHaveBeenCalled();
  });
});

describe("a page view's workspace", () => {
  it("is told the workspace's name beside its slug when the shell knows it", async () => {
    const seen: PageContext[] = [];
    const deps: PageDeps = {
      load: () => Promise.resolve("export function mount() {}"),
      moduleUrl: () => URL_OF_MODULE,
      importModule: () => Promise.resolve({ mount: (_root: HTMLElement, ctx: PageContext) => { seen.push(ctx); } }),
      call: () => Promise.resolve(null),
      plugin: "board",
      workspace: "dev",
      warn: () => undefined,
    };
    const named = new PageRuntime(deps, { slot: "dashboard.panel", context: {}, workspace: { slug: "dev", name: "Development" }, plugin: "board" });
    const bare = new PageRuntime(deps, { slot: "dashboard.panel", context: {} });
    document.body.append(named.host, bare.host);
    await named.start();
    await bare.start();
    expect(seen[0]).toMatchObject({ workspace: "dev", workspaceName: "Development", plugin: "board" });
    expect(seen[1]).not.toHaveProperty("workspaceName");
  });
});
