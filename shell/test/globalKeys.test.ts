// The desktop app's system-wide keys (wiki: Screenshot plugin, "5. Shell: wiring the key"): which
// keys the workspace on screen wants held, the sync of the app's registrations with them (register,
// rebind, clear, workspace switch, removal, a key another program holds), and a press's event
// running the command with the capture's handle in its notice. `invoke` and `listen` are faked.

import type { CaptureInfo } from "@bindings/CaptureInfo";
import type { CommandEntry } from "@bindings/CommandEntry";
import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import { describe, expect, it, vi } from "vitest";
import { overridesOf } from "../src/keys/keymap";
import { createGlobalKeySync, handleGlobalKey, wantedGlobalKeys, type GlobalKeyDeps, type WantedKey } from "../src/state/globalKeys";
import type { RunnableCommand } from "../src/state/keymap";
import type { TauriBridge } from "../src/state/tauriBridge";

const request = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../src/state/client", () => ({
  connection: { request, onReady: () => undefined, onPluginEvent: () => () => undefined, onPluginReloaded: () => () => undefined },
  messageOf: (error: unknown) => (error instanceof Error ? error.message : String(error)),
  useTopic: () => () => ({ status: "loading" }),
}));
vi.mock("../src/state/router", () => ({ navigate: () => undefined, currentSearch: () => "", route: () => ({ name: "home" }) }));
vi.mock("../src/state/toasts", () => ({ toasts: { pushView: () => undefined } }));

// The real keymap runnable and notice route: a press reaches the plugin's views as the notice.
const { pluginRunnable } = await import("../src/state/keymap");
const { listenToViewEvents } = await import("../src/state/plugins");

function grant(id: string): PluginGrant {
  return { plugin: id, version: "1.0.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
}

const CAPTURE: CommandEntry = { id: "capture", title: "Take a screenshot", keys: ["Alt+P"], global: true, event: "capture" };

function plugin(over: Partial<PluginView> = {}): PluginView {
  return {
    id: "screenshot", name: "Screenshot", version: "1.0.0", description: "", added: grant("screenshot"), state: "no-backend", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [CAPTURE], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null,
    host: ["capture.window", "capture.screen", "clipboard.write", "globalKey"], ui: null, frames: {}, ...over,
  };
}

/** The runnable the keymap makes in workspace `dev`. */
function runnable(p: PluginView = plugin(), command: CommandEntry = CAPTURE): RunnableCommand {
  return pluginRunnable("dev", { plugin: p, command, key: `${p.id}.${command.id}` });
}

/** What the plugin's running views in `dev` hear, as the notice's data. */
function heard(id = "screenshot"): { got: unknown[]; stop: () => void } {
  const got: unknown[] = [];
  const stop = listenToViewEvents("dev", id, { viewEvent: (name, data) => { if (name === "capture") got.push(data); } });
  return { got, stop };
}

/** A fake app: records `global_key_set` calls; `answer` says what each answers. */
function fakeApp(answer: (keys: string | null) => unknown = () => "ok") {
  const calls: { id: unknown; keys: unknown }[] = [];
  const bridge: TauriBridge = {
    invoke: <T,>(command: string, args?: Record<string, unknown>) => {
      if (command !== "global_key_set") return Promise.reject(new Error(`unexpected ${command}`));
      calls.push({ id: args?.id, keys: args?.keys });
      const a = answer((args?.keys as string | null | undefined) ?? null);
      return a instanceof Error ? Promise.reject(a) : Promise.resolve(a as T);
    },
    listen: () => Promise.resolve(() => undefined),
  };
  const reports = { taken: vi.fn<(keys: string, title: string) => void>(), failed: vi.fn<(title: string, reason: string) => void>() };
  const sync = createGlobalKeySync(() => Promise.resolve(bridge), reports);
  return { calls, reports, sync };
}

const want = (keys: string): Map<string, WantedKey> => new Map([["screenshot.capture", { keys, title: "Take a screenshot" }]]);
const NONE = new Map<string, WantedKey>();

describe("the keys the workspace on screen wants held", () => {
  it("holds a global command's key for a plugin granted globalKey", () => {
    expect(wantedGlobalKeys([runnable()], new Map())).toEqual(want("Alt+P"));
  });

  it("follows the person's binding, and its reset to the default", () => {
    const rebound = overridesOf([{ owner: "screenshot", command: "capture", keys: ["Ctrl+Shift+S"] }]);
    expect(wantedGlobalKeys([runnable()], rebound).get("screenshot.capture")?.keys).toBe("Ctrl+Shift+S");
    expect(wantedGlobalKeys([runnable()], overridesOf([])).get("screenshot.capture")?.keys).toBe("Alt+P");
  });

  it("holds none for a cleared key", () => {
    const cleared = overridesOf([{ owner: "screenshot", command: "capture", keys: [] }]);
    expect(wantedGlobalKeys([runnable()], cleared).size).toBe(0);
  });

  it("holds none without globalKey in the served grant, for a plugin not added, or a command not global", () => {
    expect(wantedGlobalKeys([runnable(plugin({ host: ["capture.window"] }))], new Map()).size).toBe(0);
    expect(wantedGlobalKeys([runnable(plugin({ added: null }))], new Map()).size).toBe(0);
    expect(wantedGlobalKeys([runnable(plugin(), { ...CAPTURE, global: false })], new Map()).size).toBe(0);
  });

  it("holds none when the plugin is gone from the workspace on screen (removed, or another workspace)", () => {
    expect(wantedGlobalKeys([], new Map()).size).toBe(0);
  });
});

describe("the sync with the app", () => {
  it("registers the wanted key once", async () => {
    const app = fakeApp();
    await app.sync.apply(want("Alt+P"));
    await app.sync.apply(want("Alt+P"));
    expect(app.calls).toEqual([{ id: "screenshot.capture", keys: "Alt+P" }]);
  });

  it("moves the key on a rebind, releases it on a clear", async () => {
    const app = fakeApp();
    await app.sync.apply(want("Alt+P"));
    await app.sync.apply(want("Ctrl+Shift+S"));
    await app.sync.apply(NONE);
    expect(app.calls).toEqual([
      { id: "screenshot.capture", keys: "Alt+P" },
      { id: "screenshot.capture", keys: "Ctrl+Shift+S" },
      { id: "screenshot.capture", keys: null },
    ]);
  });

  it("releases it when another workspace is shown, and takes it again on the way back", async () => {
    const app = fakeApp();
    await app.sync.apply(want("Alt+P"));
    await app.sync.apply(NONE);
    await app.sync.apply(want("Alt+P"));
    expect(app.calls.map((c) => c.keys)).toEqual(["Alt+P", null, "Alt+P"]);
  });

  it("takes up a change made while a call is under way, in order, ending on the last", async () => {
    const app = fakeApp();
    void app.sync.apply(want("Alt+P"));
    void app.sync.apply(want("Alt+Q"));
    await app.sync.apply(NONE);
    expect(app.calls.map((c) => c.keys)).toEqual(["Alt+P", null]);
  });

  it("says once that another program holds the key, and does not ask again until it changes", async () => {
    const app = fakeApp((keys) => (keys === "Alt+P" ? "taken" : "ok"));
    await app.sync.apply(want("Alt+P"));
    await app.sync.apply(want("Alt+P"));
    expect(app.reports.taken).toHaveBeenCalledTimes(1);
    expect(app.reports.taken).toHaveBeenCalledWith("Alt+P", "Take a screenshot");
    // A workspace switch and back asks again, but the person is not told twice.
    await app.sync.apply(NONE);
    await app.sync.apply(want("Alt+P"));
    expect(app.reports.taken).toHaveBeenCalledTimes(1);
    await app.sync.apply(want("Alt+O"));
    expect(app.calls.map((c) => c.keys)).toEqual(["Alt+P", null, "Alt+P", "Alt+O"]);
    expect(app.reports.failed).not.toHaveBeenCalled();
  });

  it("reports a refusal in the app's words and does not retry it in a loop", async () => {
    const app = fakeApp(() => new Error("\"Alt+Ü\" ends on \"Ü\", which cannot be a system-wide key."));
    await app.sync.apply(want("Alt+Ü"));
    expect(app.reports.failed).toHaveBeenCalledWith("Take a screenshot", expect.stringContaining("cannot be a system-wide key"));
    expect(app.calls).toHaveLength(1);
  });
});

describe("a press of the system-wide key", () => {
  const INFO: CaptureInfo = { handle: "cap_0123456789abcdef0123456789abcdef", width: 2560, height: 1440, scale: 1.5 };

  function deps(commands: RunnableCommand[], workspace: string | null = "dev") {
    const d = {
      workspace,
      commands,
      context: () => ({ route: "/w/dev" }),
      hold: vi.fn<GlobalKeyDeps["hold"]>(),
      noteInput: vi.fn<() => void>(),
      failed: vi.fn<(title: string, message: string) => void>(),
    };
    return d;
  }

  it("sends the plugin's views the notice with source global and the capture's handle, kept for that plugin, and counts as input", () => {
    const views = heard();
    const other = heard("git");
    const d = deps([runnable()]);
    expect(handleGlobalKey({ id: "screenshot.capture", capture: INFO, error: null }, d)).toBe(true);
    expect(views.got).toEqual([{ source: "global", capture: INFO.handle }]);
    expect(other.got).toEqual([]);
    other.stop();
    expect(d.hold).toHaveBeenCalledWith("dev", "screenshot", INFO);
    expect(d.noteInput).toHaveBeenCalledOnce();
    // No backend is asked.
    expect(request).not.toHaveBeenCalled();
    views.stop();
  });

  it("on unsupported, runs without a capture: ui-capture takes the window", () => {
    const views = heard();
    const d = deps([runnable()]);
    handleGlobalKey({ id: "screenshot.capture", capture: null, error: { code: "unsupported", message: "Not on this system." } }, d);
    expect(views.got).toEqual([{ source: "global" }]);
    expect(d.hold).not.toHaveBeenCalled();
    views.stop();
  });

  it("on a failed capture, tells the person and opens nothing", () => {
    const views = heard();
    const d = deps([runnable()]);
    expect(handleGlobalKey({ id: "screenshot.capture", capture: null, error: { code: "capture-failed", message: "No monitor." } }, d)).toBe(false);
    expect(views.got).toEqual([]);
    views.stop();
    expect(d.failed).toHaveBeenCalledWith("Take a screenshot", "No monitor.");
    expect(d.noteInput).not.toHaveBeenCalled();
  });

  it("does nothing for a command the workspace on screen does not have, or a plugin not granted globalKey", () => {
    const views = heard();
    expect(handleGlobalKey({ id: "other.capture", capture: INFO, error: null }, deps([runnable()]))).toBe(false);
    expect(handleGlobalKey({ id: "screenshot.capture", capture: INFO, error: null }, deps([runnable()], null))).toBe(false);
    expect(handleGlobalKey({ id: "screenshot.capture", capture: INFO, error: null }, deps([runnable(plugin({ host: [] }))]))).toBe(false);
    expect(views.got).toEqual([]);
    views.stop();
  });

  it("ignores a payload it cannot read", () => {
    const d = deps([runnable()]);
    expect(handleGlobalKey(null, d)).toBe(false);
    expect(handleGlobalKey({ id: 3 }, d)).toBe(false);
    // A malformed capture is not handed on: the command runs as without one only on `unsupported`.
    expect(handleGlobalKey({ id: "screenshot.capture", capture: { handle: 1 }, error: null }, d)).toBe(true);
    expect(d.hold).not.toHaveBeenCalled();
  });
});
