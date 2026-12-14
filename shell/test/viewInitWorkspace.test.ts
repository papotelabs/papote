// What a view's `init` tells of where it is (`workspace`, `plugin`), in its first `init` and in a
// repeat; and the route of a plugin's settings page (`pluginSettingsRoute`), which a view's
// `navigate` and a `ui-link` both follow as written.

import { pluginSettingsRoute } from "@papote/plugin";
import { describe, expect, it } from "vitest";
import type { NavigateMessage } from "../src/plugins/protocol";
import { ViewRuntime, type ViewSetup } from "../src/plugins/runtime";
import { viewWorkspaceOf } from "../src/plugins/viewWorkspace";
import { statusLinkRoute } from "../src/state/statusLink";
import { workspaceLinkRoute } from "../src/state/workspaceLink";
import { FakeWorker } from "./fakes";

function setup(extra: Partial<ViewSetup>, workspace: string | null = "dev") {
  const worker = new FakeWorker();
  const moves: NavigateMessage[] = [];
  const rt = new ViewRuntime(
    {
      load: () => Promise.resolve("// view"),
      spawn: () => worker,
      call: () => Promise.resolve(null),
      setTimer: () => 1,
      clearTimer: () => undefined,
      later: () => undefined,
      navigate: (m) => { moves.push(m); },
      workspace,
    },
    { slot: "conversation.card", context: {}, ...extra },
  );
  return { rt, worker, moves };
}

describe("a view's init", () => {
  it("carries the workspace and the plugin, and again in a repeated init", async () => {
    const t = setup({ workspace: { slug: "dev", name: "Development" }, plugin: "acme" });
    await t.rt.start();
    expect(t.worker.posted[0]).toMatchObject({ t: "init", slot: "conversation.card", workspace: { slug: "dev", name: "Development" }, plugin: "acme" });
    t.rt.setEnvironment({ size: "wide" });
    expect(t.worker.posted[1]).toMatchObject({ t: "init", size: "wide", workspace: { slug: "dev", name: "Development" }, plugin: "acme" });
  });

  it("leaves both out when the shell knows neither", async () => {
    const t = setup({});
    await t.rt.start();
    expect(t.worker.posted[0]).not.toHaveProperty("workspace");
    expect(t.worker.posted[0]).not.toHaveProperty("plugin");
  });
});

describe("viewWorkspaceOf", () => {
  const list = [{ slug: "dev", name: "Development" }, { slug: "docs", name: "Docs" }];
  it("names the workspace from the list, its slug while the list lacks it, none for no workspace", () => {
    expect(viewWorkspaceOf("docs", list)).toEqual({ slug: "docs", name: "Docs" });
    expect(viewWorkspaceOf("new", list)).toEqual({ slug: "new", name: "new" });
    expect(viewWorkspaceOf("", list)).toBeUndefined();
  });
});

describe("a plugin's settings route from a view", () => {
  it("is an in-app route a ui-link follows as written, and papote:settings resolves to its old form, which redirects", () => {
    const route = pluginSettingsRoute("dev", "acme", "token");
    expect(route).toBe("/settings/plugins/plugin/acme?ws=dev#setting-token");
    expect(statusLinkRoute(route)).toBe(route);
    expect(workspaceLinkRoute("papote:settings/plugins/acme#setting-token", "dev")).toBe("/settings/plugins/acme?ws=dev#setting-token");
  });

  it("is followed by navigate from any slot, as written or as papote:settings", async () => {
    const t = setup({ workspace: { slug: "dev", name: "Development" }, plugin: "acme" });
    await t.rt.start();
    t.worker.emit({ t: "navigate", route: pluginSettingsRoute("dev", "acme") });
    t.worker.emit({ t: "navigate", route: "papote:settings/plugins/acme#setting-token" });
    expect(t.moves).toEqual([
      { t: "navigate", route: "/settings/plugins/plugin/acme?ws=dev" },
      { t: "navigate", route: "/settings/plugins/acme?ws=dev#setting-token" },
    ]);
    expect(t.worker.kinds()).toEqual(["init"]);
  });
});
