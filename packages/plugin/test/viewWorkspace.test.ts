// A view told its workspace and plugin in `init` (`init.workspace`, `init.plugin`): `workspace()`
// reads them, `settingsRoute(key?)` builds its own plugin's settings page from them, and
// `pluginSettingsRoute` is that route for any plugin and workspace.
import { describe, expect, expectTypeOf, it } from "vitest";
import { pluginSettingsRoute } from "../src/links";
import type { InitMessage, ShellMessage, ViewWorkspace } from "../src/protocol";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const base = { t: "init", api: 1, slot: "dashboard.panel", context: {}, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

describe("pluginSettingsRoute", () => {
  it("is the plugin's settings page in the workspace, with a setting's anchor when given a key", () => {
    expect(pluginSettingsRoute("dev", "acme")).toBe("/settings/plugins/plugin/acme?ws=dev");
    expect(pluginSettingsRoute("dev", "acme", "token")).toBe("/settings/plugins/plugin/acme?ws=dev#setting-token");
    expect(pluginSettingsRoute("dev", "acme", "")).toBe("/settings/plugins/plugin/acme?ws=dev");
  });

  it("gives a plugin named like a page of the Plugins category its own settings page", () => {
    expect(pluginSettingsRoute("dev", "marketplace")).toBe("/settings/plugins/plugin/marketplace?ws=dev");
  });

  it("encodes what it puts in", () => {
    expect(pluginSettingsRoute("my ws", "a/b", "x y#z")).toBe("/settings/plugins/plugin/a%2Fb?ws=my+ws#setting-x%20y%23z");
  });
});

describe("a view's workspace and settings route", () => {
  it("knows neither before init", () => {
    const { port } = fakePort();
    const v = createView(port);
    expect(v.workspace()).toBeNull();
    expect(v.settingsRoute("token")).toBeNull();
  });

  it("reads init.workspace and init.plugin, in any slot", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    let seen: InitMessage | null = null;
    v.onInit((_context, init) => { seen = init; });
    shell({ ...base, workspace: { slug: "dev", name: "Development" }, plugin: "acme" });
    expect(v.workspace()).toEqual({ slug: "dev", name: "Development" });
    expect(seen).toMatchObject({ workspace: { slug: "dev", name: "Development" }, plugin: "acme" });
    expect(v.settingsRoute()).toBe("/settings/plugins/plugin/acme?ws=dev");
    expect(v.settingsRoute("token")).toBe("/settings/plugins/plugin/acme?ws=dev#setting-token");
  });

  it("keeps the first init's workspace when init is sent again", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    v.onInit(() => undefined);
    shell({ ...base, workspace: { slug: "dev", name: "Development" }, plugin: "acme" });
    shell({ ...base, size: "wide", workspace: { slug: "other", name: "Other" }, plugin: "evil" });
    expect(v.environment()?.size).toBe("wide");
    expect(v.workspace()).toEqual({ slug: "dev", name: "Development" });
    expect(v.settingsRoute()).toBe("/settings/plugins/plugin/acme?ws=dev");
  });

  it("answers null from a shell that sends no workspace or plugin, or a malformed one", () => {
    const older = fakePort();
    const v1 = createView(older.port);
    older.shell({ ...base });
    expect(v1.workspace()).toBeNull();
    expect(v1.settingsRoute()).toBeNull();

    const noPlugin = fakePort();
    const v2 = createView(noPlugin.port);
    noPlugin.shell({ ...base, workspace: { slug: "dev", name: "Development" } });
    expect(v2.workspace()).toEqual({ slug: "dev", name: "Development" });
    expect(v2.settingsRoute()).toBeNull();

    const bad = fakePort();
    const v3 = createView(bad.port);
    bad.shell({ ...base, workspace: { slug: 3, name: "x" }, plugin: "acme" } as unknown as ShellMessage);
    expect(v3.workspace()).toBeNull();
    expect(v3.settingsRoute()).toBeNull();
  });

  it("types the workspace", () => {
    expectTypeOf<ReturnType<ReturnType<typeof createView>["workspace"]>>().toEqualTypeOf<ViewWorkspace | null>();
    expectTypeOf<InitMessage["workspace"]>().toEqualTypeOf<ViewWorkspace | undefined>();
  });
});
