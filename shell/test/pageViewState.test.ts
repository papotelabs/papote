// @vitest-environment jsdom
// A page view's `ctx.state` (plugins/pageRuntime.ts): the worker view's `viewState`, the same
// checks, sent with the view's own workspace and plugin; refused without a workspace, and once
// the view went.

import type { PageContext } from "@papote/plugin/page";
import { describe, expect, it, vi } from "vitest";
import { PageRuntime, type PageDeps } from "../src/plugins/pageRuntime";
import type { ViewStateDeps } from "../src/plugins/viewState";

async function mounted(viewState: ViewStateDeps | null) {
  let ctx: PageContext | null = null;
  const deps: PageDeps = {
    load: () => Promise.resolve(""),
    moduleUrl: () => "blob:papote/1",
    importModule: () => Promise.resolve({ mount: (_r: ShadowRoot, c: PageContext) => { ctx = c; } }),
    call: () => Promise.resolve(null),
    plugin: "board",
    workspace: "dev",
    viewState,
    warn: () => undefined,
  };
  const rt = new PageRuntime(deps, { slot: "shell.tab", context: {} });
  document.body.append(rt.host);
  await rt.start();
  const view = ctx as unknown as PageContext;
  if (view.state === undefined) throw new Error("no ctx.state");
  return { rt, state: view.state };
}

const refused = (code: string | number): unknown => expect.objectContaining({ name: "CallError", code });

describe("a page view's ctx.state", () => {
  it("reads and writes the view's own store", async () => {
    const get = vi.fn<ViewStateDeps["get"]>(() => Promise.resolve({ sort: "date" }));
    const set = vi.fn<ViewStateDeps["set"]>(() => Promise.resolve());
    const { state } = await mounted({ get, set });
    await expect(state.get("sort")).resolves.toBe("date");
    expect(get).toHaveBeenCalledWith(["sort"]);
    await expect(state.getAll()).resolves.toEqual({ sort: "date" });
    expect(get).toHaveBeenLastCalledWith(undefined);
    await state.set("sort", "name");
    expect(set).toHaveBeenCalledWith("sort", "name");
  });

  it("refuses a bad key or value before anything is sent", async () => {
    const set = vi.fn<ViewStateDeps["set"]>(() => Promise.resolve());
    const { state } = await mounted({ get: () => Promise.resolve({}), set });
    await expect(state.set("bad key", 1)).rejects.toEqual(refused("invalid"));
    await expect(state.getAll(["ok", 3] as unknown as string[])).rejects.toEqual(refused("invalid"));
    expect(set).not.toHaveBeenCalled();
  });

  it("is refused without a workspace, and once the view went", async () => {
    const { state } = await mounted(null);
    await expect(state.get("sort")).rejects.toEqual(refused("no-workspace"));
    const other = await mounted({ get: () => Promise.resolve({}), set: () => Promise.resolve() });
    other.rt.dispose();
    await expect(other.state.set("sort", "x")).rejects.toEqual(refused("disposed"));
  });

  it("passes on the server's failure as a CallError", async () => {
    const { state } = await mounted({ get: () => Promise.reject(new Error("down")), set: () => Promise.resolve() });
    await expect(state.get("sort")).rejects.toEqual(expect.objectContaining({ name: "CallError" }));
  });
});
