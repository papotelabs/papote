// The plugins held back after an install, an update, an Undo or a Reload (`heldBack`): the
// workspaces where the plugin does not run now, because its grant there was given to another copy
// or it gained a backend. Each message that tells the result says so in one more sentence.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { installed, offer, plan, planResult } from "./pluginUpdateFakes";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const handlers = new Map<string, (params: unknown) => Promise<unknown>>();
  return {
    calls,
    handlers,
    reload: null as ((key: string) => Promise<unknown>) | null,
    sourceReload: null as ((id: string) => Promise<unknown>) | null,
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        const h = handlers.get(method);
        return h ? h(params) : Promise.reject(new Error(`no answer for ${method}`));
      },
      onPluginInstalledChanged: () => () => {},
      onPluginUpdatesChanged: () => () => {},
      onPluginSourcesChanged: () => () => {},
      onPluginReloaded: () => () => {},
      onReady: () => () => {},
    },
  };
});

vi.mock("../src/state/papoteUpdateStep", () => ({
  papoteUpdate: () => null,
  runPapoteUpdate: () => Promise.reject(new Error("no Papote update in these tests")),
  openGeneral: () => {},
}));
vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  workspaces: { list: [{ slug: "papote", name: "Papote" }, { slug: "notes", name: "Notes" }] },
}));
vi.mock("../src/state/plugins", () => ({ reloadPlugin: (key: string) => fake.reload?.(key) ?? Promise.reject(new Error("no reload")) }));
vi.mock("../src/state/pluginSources", () => ({ reloadSourceFolder: (id: string) => fake.sourceReload?.(id) ?? Promise.reject(new Error("no reload")) }));

const { heldBackText, heldBackOfMany } = await import("../src/state/installStrings");
const { afterInstall, undoLast } = await import("../src/state/installFlow");
const { cancelUpdateAll, confirmUpdateAll, startUpdateAll } = await import("../src/state/updateRun");
const { createFolderReload, createSourceReload } = await import("../src/state/sourceReload");
const { toasts } = await import("../src/state/toasts");

const NAMES: Record<string, string> = { papote: "Papote", notes: "Notes" };
const ws = (slug: string) => NAMES[slug] ?? slug;
const held = (...slugs: string[]) => slugs.map((workspace) => ({ workspace, reason: `given to another copy in ${workspace}` }));
const flush = () => new Promise((r) => setTimeout(r, 0));
const lastToast = (): string | null => {
  const [t] = toasts.list;
  return t?.kind === "view" ? t.view.text : null;
};

beforeEach(() => {
  fake.calls.length = 0;
  fake.handlers.clear();
  fake.reload = null;
  fake.sourceReload = null;
  cancelUpdateAll();
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

describe("the held-back sentence", () => {
  it("is nothing when the answer has no list, an empty one or a malformed one", () => {
    for (const value of [undefined, null, [], "papote", {}, [{}], [{ workspace: 3 }], [{ workspace: "" }], [null]]) {
      expect(heldBackText(value, ws), JSON.stringify(value)).toBe("");
    }
  });

  it("names the workspaces as the other messages do, each once", () => {
    expect(heldBackText(held("papote"), ws)).toBe("It does not run in Papote until it is removed there and added again: its page says why.");
    expect(heldBackText(held("papote", "notes", "papote"), ws)).toBe("It does not run in Papote and Notes until it is removed there and added again: its page says why.");
    expect(heldBackText(held("gone"), ws)).toBe("It does not run in gone until it is removed there and added again: its page says why.");
  });

  it("names the plugins, singular or plural", () => {
    expect(heldBackText(held("notes"), ws, ["Git"])).toBe("Git does not run in Notes until it is removed there and added again: its page says why.");
    expect(heldBackText(held("notes"), ws, ["Git", "Jira"])).toBe("Git and Jira do not run in Notes until they are removed there and added again: their pages say why.");
  });

  it("groups several plugins held back in the same workspaces, one sentence a group", () => {
    const text = heldBackOfMany(
      [{ name: "Git", heldBack: held("papote") }, { name: "Files" }, { name: "Jira", heldBack: held("papote") }, { name: "Notes", heldBack: held("notes", "papote") }],
      ws,
    );
    expect(text).toBe(
      "Git and Jira do not run in Papote until they are removed there and added again: their pages say why. "
      + "Notes does not run in Notes and Papote until it is removed there and added again: its page says why.",
    );
    expect(heldBackOfMany([{ name: "Git", heldBack: [] }, { name: "Files" }], ws)).toBe("");
  });
});

describe("after an install or an Undo", () => {
  it("adds the sentence to the update's toast, and nothing when the plugin runs everywhere", () => {
    afterInstall({ ...installed("files"), heldBack: held("papote", "notes"), warnings: [] }, "Files", "1.0.0");
    expect(lastToast()).toBe("Files was updated to 1.1.0. 1.0.0 is kept until the next update. It does not run in Papote and Notes until it is removed there and added again: its page says why.");
    afterInstall({ ...installed("files"), heldBack: [], warnings: [] }, "Files", "1.0.0");
    expect(lastToast()).toBe("Files was updated to 1.1.0. 1.0.0 is kept until the next update.");
  });

  it("adds it after an install and add too", () => {
    afterInstall({ ...installed("files", null), kind: "new", heldBack: held("notes"), warnings: [] }, "Files", null, { add: { workspaceName: "Papote", outcome: { kind: "added" } } });
    expect(lastToast()).toMatch(/ It does not run in Notes until it is removed there and added again: its page says why\.$/);
  });

  it("adds it after an Undo", async () => {
    fake.handlers.set("plugin.undoInstall", () => Promise.resolve({ ...installed("files", null), heldBack: held("papote"), warnings: [] }));
    await undoLast("files", "Files");
    expect(lastToast()).toBe("Files is back to 1.0.0. It does not run in Papote until it is removed there and added again: its page says why.");
  });
});

describe("after Update all and its Undo", () => {
  it("names the plugins held back, by name", async () => {
    fake.handlers.set("plugin.sourcePlan", (params) => Promise.resolve(planResult(plan((params as { plugin: string }).plugin))));
    await startUpdateAll([offer("git"), offer("files")], (id) => id.toUpperCase());
    fake.handlers.set("plugin.install", (params) => {
      const plugin = (params as { planId: string }).planId.slice(5);
      return Promise.resolve({ ...installed(plugin), ...(plugin === "git" ? { heldBack: held("notes") } : {}) });
    });
    await confirmUpdateAll();
    expect(lastToast()).toBe("2 plugins updated. GIT does not run in Notes until it is removed there and added again: its page says why.");
    const [toast] = toasts.list;
    fake.handlers.set("plugin.undoInstall", (params) => Promise.resolve({ ...installed((params as { plugin: string }).plugin, null), heldBack: held("papote") }));
    if (toast) toasts.act(toast.id);
    for (let i = 0; i < 4; i += 1) await flush();
    expect(lastToast()).toBe("2 updates undone. FILES and GIT do not run in Papote until they are removed there and added again: their pages say why.");
  });
});

describe("after a Reload", () => {
  it("adds the sentence to a plugin's Reload line", async () => {
    fake.reload = (key) => Promise.resolve({ plugin: key, version: "1.0.1", ungranted: [], heldBack: held("papote") });
    const row = createSourceReload(() => ["files"], () => "Files");
    await row.reload();
    expect(row.summary()).toBe("1 plugin reloaded. Files does not run in Papote until it is removed there and added again: its page says why.");
  });

  it("adds it to a local folder's Reload line, and nothing when none is held back", async () => {
    fake.sourceReload = () => Promise.resolve({ plugins: [{ plugin: "git", version: "1", ungranted: [], heldBack: held("notes") }, { plugin: "files", version: "1", ungranted: [] }], refused: [] });
    const row = createFolderReload(() => "dev", () => "dev", (key) => key.toUpperCase());
    await row.reload();
    expect(row.summary()).toBe("2 plugins reloaded. GIT does not run in Notes until it is removed there and added again: its page says why.");
    fake.sourceReload = () => Promise.resolve({ plugins: [{ plugin: "git", version: "1", ungranted: [], heldBack: [] }], refused: [] });
    await row.reload();
    expect(row.summary()).toBe("1 plugin reloaded.");
  });
});
