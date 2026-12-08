// Settings' own modules with hostile input: plugin-supplied names that look like placeholders,
// markup, bidi and control characters; wrong or missing fields in what a source or the server
// answers; calls that fail or never answer. Nothing throws out of a press, a menu or a string.

import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import type { PluginSourceReloadResult } from "@bindings/PluginSourceReloadResult";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { SEPARATOR, type MenuAction, type MenuEntry } from "../src/ui/lib/contextMenu";

const fake = vi.hoisted(() => ({ reload: vi.fn<(key: string) => Promise<unknown>>(), sourceReload: vi.fn<(id: string) => Promise<unknown>>(), copied: [] as string[] }));

vi.mock("../src/state/plugins", () => ({ reloadPlugin: (key: string) => fake.reload(key) }));
vi.mock("../src/state/pluginSources", () => ({ reloadSourceFolder: (id: string) => fake.sourceReload(id) }));
vi.mock("../src/ui/lib/textMenu", () => ({ copyText: (text: string) => { fake.copied.push(text); return Promise.resolve(); } }));

const { createFolderReload, createSourceReload } = await import("../src/state/sourceReload");
const { keptSecretEntries, pluginCardEntries, secretSettingEntries, smt, storeEntries } = await import("../src/ui/settings/settingsMenus");
const { st, settingsCount } = await import("../src/ui/settings/pluginSettingsStrings");
const { lt } = await import("../src/ui/settings/logSettingsStrings");

const HOSTILE_NAMES = [
  "", " ", "a".repeat(100_000), "{workspace}", "{plugin}", "{}", "{__proto__}", "{constructor}", "{toString}",
  "$&", "$1", "$$", "$`", "<img src=x onerror=alert(1)>", "<script>alert(1)</script>", "\u202Eevil\u202C", "\u2066x\u2069",
  "a\u0000b", "line\nbreak", "​​", "__proto__", "constructor", "😀".repeat(1000), "\uD800",
];

const actions = (entries: readonly MenuEntry[]): MenuAction[] => entries.filter((e): e is MenuAction => e !== SEPARATOR && "run" in e);
const noop = () => undefined;

beforeEach(() => {
  fake.reload.mockReset();
  fake.sourceReload.mockReset();
  fake.copied.length = 0;
});

describe("menu labels with a hostile plugin or workspace name", () => {
  it("puts the name in as plain text, once, whatever it looks like", () => {
    for (const name of HOSTILE_NAMES) {
      expect(smt("plugin.add", { workspace: name }), JSON.stringify(name.slice(0, 20))).toBe(`Add to ${name}…`);
      expect(smt("secret.openSettings", { plugin: name }), JSON.stringify(name.slice(0, 20))).toBe(`Open ${name}'s settings`);
    }
  });

  it("does not fill a placeholder that a name carries", () => {
    expect(smt("secret.openSettings", { plugin: "{plugin}" })).toBe("Open {plugin}'s settings");
    expect(st("log.open", { plugin: "{workspace}" })).toBe("Open {workspace}'s Activity");
  });

  it("copies exactly the id it was given, never a label", () => {
    for (const id of HOSTILE_NAMES) {
      const entries = pluginCardEntries(
        { id, added: true, refused: false, hasTab: true, removeBlocked: false, reloading: false, workspaceName: id },
        { open: noop, page: noop, settings: noop, reload: noop, change: noop },
      );
      actions(entries).find((a) => a.id === "plugin.copy-id")?.run();
    }
    expect(fake.copied).toEqual(HOSTILE_NAMES);
  });

  it("builds the kept-secret menu for a hostile plugin name and reference", () => {
    for (const name of HOSTILE_NAMES) {
      const entries = keptSecretEntries({ reference: name, pluginName: name }, noop);
      expect(actions(entries).map((a) => a.id)).toEqual(["secret.open-settings", "secret.copy-ref"]);
    }
  });
});

describe("pluginCardEntries: states that cannot be", () => {
  const base = { id: "git", workspaceName: "w", hasTab: true, removeBlocked: false, reloading: false };
  const ops = { open: noop, page: noop, settings: noop, reload: noop, change: noop };

  it("a refused card offers neither Add nor Remove, added or not", () => {
    for (const added of [true, false]) {
      const ids = actions(pluginCardEntries({ ...base, added, refused: true }, ops)).map((a) => a.id);
      expect(ids).not.toContain("plugin.add");
      expect(ids).not.toContain("plugin.remove");
      expect(ids).not.toContain("plugin.settings");
      expect(ids).toContain("plugin.copy-id");
    }
  });

  it("a plugin that is not added has no Open, Settings or Reload", () => {
    const ids = actions(pluginCardEntries({ ...base, added: false, refused: false }, ops)).map((a) => a.id);
    expect(ids).toEqual(["plugin.page", "plugin.add", "plugin.copy-id"]);
  });
});

describe("secretSettingEntries: every combination of its facts", () => {
  it("offers Unlock when locked, nothing of its own while editing, else Set or Replace and Clear", () => {
    for (const locked of [true, false]) for (const isSet of [true, false]) for (const busy of [true, false]) for (const editing of [true, false]) for (const known of [true, false, null]) {
      const entries = secretSettingEntries({ reference: "r", locked, isSet, busy, known, editing }, { unlock: noop, open: noop, clear: noop });
      const ids = actions(entries).map((a) => a.id);
      const own = ids.filter((id) => id !== "secret.copy-ref");
      if (locked) expect(own).toEqual(["secret.unlock"]);
      else if (editing) expect(own).toEqual([]);
      else expect(own).toEqual(isSet ? ["secret.replace", "secret.clear"] : ["secret.set"]);
      expect(ids.at(-1)).toBe("secret.copy-ref");
    }
  });

  it("greys Set when the store is known to refuse, not when it is unknown", () => {
    const set = (known: boolean | null) =>
      actions(secretSettingEntries({ reference: "r", locked: false, isSet: false, busy: false, known, editing: false }, { unlock: noop, open: noop, clear: noop })).find((a) => a.id === "secret.set");
    expect(set(false)?.disabled).toBe(true);
    expect(set(null)?.disabled).toBe(false);
    expect(set(true)?.disabled).toBe(false);
  });
});

describe("storeEntries: a state the server never sent", () => {
  it("offers nothing for an unknown, empty or hostile state word", () => {
    for (const state of ["", "LOCKED", "locked ", "__proto__", "open\u0000", "x".repeat(10_000), "novault"]) {
      expect(storeEntries(state, false, { unlock: noop, lock: noop }), JSON.stringify(state.slice(0, 20))).toEqual([]);
    }
  });
});

describe("string tables with hostile values", () => {
  it("formats a count that is not a whole number without throwing", () => {
    for (const count of [0, -1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, Number.MAX_SAFE_INTEGER, 1e21]) {
      expect(() => settingsCount(count)).not.toThrow();
    }
  });

  it("leaves a placeholder alone when its value is missing", () => {
    expect(st("log.open", {})).toBe("Open {plugin}'s Activity");
  });

  it("does not read a prototype property as a value", () => {
    const values = JSON.parse('{"__proto__": "x"}') as Record<string, string>;
    expect(st("log.open", values)).toBe("Open {plugin}'s Activity");
    expect(lt("memory.default", {})).toBe("{n} MiB (default)");
  });

  // The catalogue takes no locale: numbers are written in the one the engine runs in (state/catalog.ts).
  it("fills a number without being handed a locale", () => {
    expect(lt("memory.default", { n: 64 })).toBe("64 MiB (default)");
  });
});

const refusal = (code: number, message: string) => new RpcFailure({ code, message });

describe("Reload of a local folder: the server misbehaves", () => {
  it("says a call that fails any way as one error on the row, and ends not busy", async () => {
    const failures: unknown[] = [
      new Error("boom"), "a string", 42, null, undefined, { code: -32602, message: "plain object" },
      refusal(codes.notFound, ""), refusal(codes.disconnected, "x"), refusal(codes.invalidParams, ""), refusal(-1, "<b>bold</b>"),
    ];
    for (const failure of failures) {
      fake.sourceReload.mockRejectedValue(failure);
      const row = createFolderReload(() => "src", () => "Src");
      await row.reload();
      expect(row.busy()).toBe(false);
      expect(row.errors()).toHaveLength(1);
      expect(row.errors()[0]?.key).toBe("src");
      expect(row.asking()).toBe(false);
    }
  });

  it("takes a malformed answer for a failed call, not a crash", async () => {
    const malformed: unknown[] = [
      undefined, null, {}, [], "ok", 7,
      { plugins: null, refused: [] }, { plugins: [], refused: null }, { plugins: {}, refused: [] },
      { plugins: [null], refused: [] }, { plugins: [{ plugin: "x", version: "1" }], refused: [] },
    ];
    for (const answer of malformed) {
      fake.sourceReload.mockResolvedValue(answer);
      const row = createFolderReload(() => "src", () => "Src");
      await expect(row.reload(), JSON.stringify(answer)).resolves.toBeUndefined();
      expect(row.busy()).toBe(false);
      expect(row.errors().length).toBeGreaterThan(0);
    }
  });

  it("keeps a hostile id, folder name and refusal text as plain text", async () => {
    for (const hostile of HOSTILE_NAMES) {
      const result: PluginSourceReloadResult = { plugins: [], refused: [hostile] };
      fake.sourceReload.mockResolvedValue(result);
      const row = createFolderReload(() => hostile, () => hostile);
      await row.reload();
      expect(row.errors()).toEqual([{ key: hostile, text: hostile }]);
      expect(fake.sourceReload).toHaveBeenLastCalledWith(hostile);
    }
  });

  it("a second answer replaces the first: no stale error stays", async () => {
    fake.sourceReload.mockRejectedValueOnce(new Error("down"));
    const row = createFolderReload(() => "src", () => "Src");
    await row.reload();
    expect(row.errors()).toHaveLength(1);
    fake.sourceReload.mockResolvedValueOnce({ plugins: [{ plugin: "a", version: "1", ungranted: [] }], refused: [] } satisfies PluginSourceReloadResult);
    await row.reload();
    expect(row.errors()).toEqual([]);
    expect(row.summary()).toBe("1 plugin reloaded.");
  });

  it("ask() with nothing waiting opens nothing, and answered() closes it", () => {
    const row = createFolderReload(() => "src", () => "Src");
    row.ask();
    expect(row.asking()).toBe(false);
    row.answered([]);
    expect(row.asking()).toBe(false);
  });
});

describe("Reload plugin by plugin: a plugin that answers wrong or never", () => {
  const ok = (plugin: string): PluginReloadResult => ({ plugin, version: "1.0.0", ungranted: [] });

  it("keeps going past a refusal and lists it by key", async () => {
    fake.reload.mockImplementation((key: string) => (key === "bad" ? Promise.reject(refusal(codes.invalidParams, "manifest: no name")) : Promise.resolve(ok(key))));
    const row = createSourceReload(() => ["a", "bad", "b"], (k) => k.toUpperCase());
    await row.reload();
    expect(row.errors()).toEqual([{ key: "bad", text: "BAD: manifest: no name" }]);
    expect(row.summary()).toBe("2 plugins reloaded. Kept as before: BAD.");
  });

  it("takes one plugin's malformed answer as a failure of the row, not a crash", async () => {
    fake.reload.mockImplementation((key: string) => Promise.resolve(key === "weird" ? ({ plugin: "weird" } as unknown as PluginReloadResult) : ok(key)));
    const row = createSourceReload(() => ["a", "weird"], (k) => k);
    await expect(row.reload()).resolves.toBeUndefined();
    expect(row.busy()).toBe(false);
    expect(row.errors().length).toBeGreaterThan(0);
  });

  it("reads the keys when Reload is pressed, not when the row was made", async () => {
    fake.reload.mockImplementation((key: string) => Promise.resolve(ok(key)));
    let keys: string[] = [];
    const row = createSourceReload(() => keys, (k) => k);
    keys = ["__proto__", "constructor"];
    await row.reload();
    expect(fake.reload.mock.calls.map((c) => c[0])).toEqual(["__proto__", "constructor"]);
  });

  it("a reload that never answers keeps the row busy and ignores more presses", () => {
    fake.reload.mockReturnValue(new Promise<never>(() => undefined));
    const row = createSourceReload(() => ["a"], (k) => k);
    void row.reload();
    expect(row.busy()).toBe(true);
    void row.reload();
    void row.reload();
    expect(fake.reload).toHaveBeenCalledTimes(1);
  });

  it("an empty list says there is no plugin to reload", async () => {
    const row = createSourceReload(() => [], (k) => k);
    await row.reload();
    expect(row.summary()).toBe("No plugin to reload.");
  });
});
