// Commands and menu items run through `plugin.runCommand` / `plugin.runMenuItem`, and the route
// they answer is followed keeping the shell's own parameters; the palette's `plugin.search` params.

import type { CommandEntry } from "@bindings/CommandEntry";
import type { MenuEntry } from "@bindings/MenuEntry";
import type { PluginView } from "@bindings/PluginView";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { searchParams } from "../src/keys/paletteSearch";
import { keepShellParams } from "../src/state/pluginAddress";

const fakes = vi.hoisted(() => ({
  request: vi.fn<(method: string, params: unknown) => Promise<unknown>>(),
  navigate: vi.fn<(to: string) => void>(),
  search: "",
  toasts: [] as string[],
}));

vi.mock("../src/state/client", () => ({
  connection: { request: fakes.request, onPluginEvent: () => () => undefined, onPluginReloaded: () => () => undefined },
  messageOf: (error: unknown) => (error instanceof Error ? error.message : String(error)),
  useTopic: () => () => ({ status: "loading" }),
}));
vi.mock("../src/state/router", () => ({
  navigate: fakes.navigate,
  currentSearch: () => fakes.search,
  route: () => ({ name: "home" }),
}));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushView: (_o: unknown, _v: unknown, _s: string, t: { text: string }) => { fakes.toasts.push(t.text); } },
}));

const { runCommand, runMenuItem } = await import("../src/state/shellMenu");
const { listenToViewEvents } = await import("../src/state/plugins");

const plugin = { id: "files", name: "Files" } as unknown as PluginView;
const command = (over: Partial<CommandEntry> = {}): CommandEntry => ({ id: "open", title: "Open", handler: "cmd_open", ...over }) as CommandEntry;

beforeEach(() => {
  fakes.request.mockReset();
  fakes.navigate.mockReset();
  fakes.search = "";
  fakes.toasts = [];
});

describe("keepShellParams", () => {
  it("adds the shell's own parameters the route does not set, and no others", () => {
    expect(keepShellParams("/w/dev/files/a%2Fb?line=4", "?c=c_1&pane=git&line=9&x=y")).toBe("/w/dev/files/a%2Fb?line=4&c=c_1&pane=git");
  });

  it("leaves a shell parameter the route sets, and a route with none", () => {
    expect(keepShellParams("/w/dev/files?c=c_2", "?c=c_1")).toBe("/w/dev/files?c=c_2");
    expect(keepShellParams("/w/dev/files", "")).toBe("/w/dev/files");
  });

  it("keeps spaces as %20", () => {
    expect(keepShellParams("/w/dev/files?q=a%20b", "?c=c_1")).toBe("/w/dev/files?q=a%20b&c=c_1");
  });
});

describe("runCommand through plugin.runCommand", () => {
  it("sends the bare command id and the context, and follows the route keeping `c`", async () => {
    fakes.search = "?c=c_1&mine=1";
    fakes.request.mockResolvedValue({ value: null, route: "/w/dev/files/src?line=3" });
    await runCommand("dev", plugin, command(), { route: "/w/dev", args: { n: 1 } });
    expect(fakes.request).toHaveBeenCalledWith("plugin.runCommand", { workspace: "dev", plugin: "files", command: "open", context: { route: "/w/dev", args: { n: 1 } } });
    expect(fakes.navigate).toHaveBeenCalledWith("/w/dev/files/src?line=3&c=c_1");
  });

  it("stays put when no route comes back", async () => {
    fakes.request.mockResolvedValue({ value: { ok: true } });
    await runCommand("dev", plugin, command());
    expect(fakes.navigate).not.toHaveBeenCalled();
    expect(fakes.toasts).toEqual([]);
  });

  it("says a refused run in a toast and does not navigate", async () => {
    fakes.request.mockRejectedValue(new Error("the handler answered a bad route"));
    await runCommand("dev", plugin, command());
    expect(fakes.toasts).toEqual(["the handler answered a bad route"]);
    expect(fakes.navigate).not.toHaveBeenCalled();
  });

  it("refuses a route that leaves the app", async () => {
    fakes.request.mockResolvedValue({ value: null, route: "//elsewhere/x" });
    await runCommand("dev", plugin, command());
    expect(fakes.navigate).not.toHaveBeenCalled();
    expect(fakes.toasts).toHaveLength(1);
  });

  it("follows a command's link without calling the core, keeping the shell's parameters", async () => {
    fakes.search = "?rpane=activity&mine=1";
    await runCommand("dev", plugin, command({ handler: undefined, link: "/w/dev/files" }));
    expect(fakes.request).not.toHaveBeenCalled();
    expect(fakes.navigate).toHaveBeenCalledWith("/w/dev/files?rpane=activity");
  });
});

describe("runMenuItem", () => {
  const request = { workspace: "dev", place: "files.tree-row", context: { path: "a.rs" }, owner: null, at: { x: 0, y: 0 }, returnFocus: null };

  it("runs a handler item through plugin.runMenuItem and follows its route", async () => {
    fakes.search = "?rpane=activity";
    fakes.request.mockResolvedValue({ value: null, route: "/w/dev/files/a.rs" });
    const entry = { id: "reveal", handler: "menu_reveal" } as unknown as MenuEntry;
    await runMenuItem(request, { plugin, entry, title: "Reveal", icon: null, keys: [], command: null });
    expect(fakes.request).toHaveBeenCalledWith("plugin.runMenuItem", { workspace: "dev", plugin: "files", item: "reveal", place: "files.tree-row", context: { path: "a.rs" } });
    expect(fakes.navigate).toHaveBeenCalledWith("/w/dev/files/a.rs?rpane=activity");
  });

  it("runs a command item through plugin.runCommand with the menu's facts", async () => {
    fakes.request.mockResolvedValue({ value: null });
    const entry = { id: "open-item", command: "open" } as unknown as MenuEntry;
    await runMenuItem(request, { plugin, entry, title: "Open", icon: null, keys: [], command: command() });
    expect(fakes.request).toHaveBeenCalledWith("plugin.runCommand", { workspace: "dev", plugin: "files", command: "open", context: { path: "a.rs" } });
  });
});

describe("searchParams", () => {
  it("names the provider by its bare id, with the route and the locale", () => {
    expect(searchParams("dev", { plugin: "files", id: "paths" }, { query: "main", seq: 3, limit: 8 }, "/w/dev?c=c_1", "fr-FR")).toEqual({
      workspace: "dev",
      plugin: "files",
      provider: "paths",
      query: "main",
      seq: 3,
      limit: 8,
      context: { route: "/w/dev?c=c_1" },
      locale: "fr-FR",
    });
  });

  it("leaves the locale out when unknown", () => {
    expect("locale" in searchParams("dev", { plugin: "files", id: "paths" }, { query: "x", seq: 1, limit: 8 }, "/", null)).toBe(false);
    expect("locale" in searchParams("dev", { plugin: "files", id: "paths" }, { query: "x", seq: 1, limit: 8 }, "/", "")).toBe(false);
  });
});

describe("runCommand of an `event` command", () => {
  const heard = (workspace: string, id: string) => {
    const got: { name: string; data: unknown }[] = [];
    const stop = listenToViewEvents(workspace, id, { viewEvent: (name, data) => { got.push({ name, data }); } });
    return { got, stop };
  };
  const capture = command({ id: "capture", handler: undefined, event: "capture", global: true });

  it("sends the plugin's own running views the notice, with how it was run, and calls no backend", async () => {
    const mine = heard("dev", "files");
    const other = heard("dev", "git");
    const elsewhere = heard("ops", "files");
    await runCommand("dev", plugin, capture, {}, "key");
    await runCommand("dev", plugin, capture, { route: "/w/dev" }, "palette");
    expect(mine.got).toEqual([{ name: "capture", data: { source: "key" } }, { name: "capture", data: { source: "palette" } }]);
    expect(other.got).toEqual([]);
    expect(elsewhere.got).toEqual([]);
    expect(fakes.request).not.toHaveBeenCalled();
    expect(fakes.navigate).not.toHaveBeenCalled();
    for (const h of [mine, other, elsewhere]) h.stop();
  });

  it("counts a run from a menu as the palette, and reaches no view once it went", async () => {
    const mine = heard("dev", "files");
    await runCommand("dev", plugin, capture);
    mine.stop();
    await runCommand("dev", plugin, capture, {}, "key");
    expect(mine.got).toEqual([{ name: "capture", data: { source: "palette" } }]);
  });
});
