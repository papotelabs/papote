// The stores read again on each `hello` and on demand take only the latest answer (state/latest.ts):
// choices, the keymap and the levels, which had no ticket, and the workspaces' agent lists, which
// are listed again on `hello` and forgotten when their workspace is gone.

import { describe, expect, it, vi } from "vitest";

interface Call { method: string; params: unknown; resolve: (v: unknown) => void; reject: (e: unknown) => void }
const fake = vi.hoisted(() => ({ calls: [] as Call[], ready: [] as (() => void)[] }));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: unknown) => new Promise((resolve, reject) => { fake.calls.push({ method, params, resolve, reject }); }),
    onReady: (h: () => void) => { fake.ready.push(h); return () => undefined; },
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

// The keymap's command runner reaches the router, which needs a page.
vi.mock("../src/state/shellMenu", () => ({ runCommand: () => undefined }));

import { RpcFailure, codes } from "../src/api/rpc";
import { choices, loadChoices, loadWorkspaceAgents, workspaceAgents } from "../src/state/choices";
import { keys, loadKeys, MAX_PER_CALL, setBindings } from "../src/state/keymap";
import { latestAnswer } from "../src/state/latest";
import { levelsState, loadLevels } from "../src/state/levels";

const settle = () => new Promise((r) => setTimeout(r, 0));
const callsOf = (method: string) => fake.calls.filter((c) => c.method === method);
const options = (model: string) => ({ agents: [{ name: model }], providers: [], approval: [] });

describe("latestAnswer", () => {
  it("applies only the newest request's answer, and none after a notice", async () => {
    const latest = latestAnswer();
    const seen: string[] = [];
    let first!: (v: string) => void;
    let second!: (v: string) => void;
    const a = latest.run(() => new Promise<string>((r) => { first = r; }), (v) => seen.push(v));
    const b = latest.run(() => new Promise<string>((r) => { second = r; }), (v) => seen.push(v));
    second("new");
    first("old");
    await Promise.all([a, b]);
    expect(seen).toEqual(["new"]);
    const failed: unknown[] = [];
    const c = latest.run(() => Promise.reject(new Error("late")), (v) => seen.push(v), (e) => failed.push(e));
    latest.supersede();
    await c;
    expect(failed).toEqual([]);
  });
});

describe("stores read again on hello", () => {
  it("choices: a Try again racing the hello reload keeps the newer answer", async () => {
    loadChoices();
    loadChoices();
    const [older, newer] = callsOf("conversation.choices");
    newer?.resolve(options("new"));
    older?.resolve(options("old"));
    await settle();
    expect(choices.options?.agents[0]?.name).toBe("new");
  });

  it("keymap: a list answered after a set does not undo it, and more than 200 is refused whole", async () => {
    loadKeys();
    const list = callsOf("keys.list").at(-1);
    const saving = setBindings([{ owner: "papote", command: "palette", keys: ["Mod+K"] }]);
    callsOf("keys.set").at(-1)?.resolve({ bindings: [{ owner: "papote", command: "palette", keys: ["Mod+K"] }], reserved: [] });
    await saving;
    list?.resolve({ bindings: [], reserved: [] });
    await settle();
    expect(keys.bindings).toHaveLength(1);
    const many = Array.from({ length: MAX_PER_CALL + 1 }, (_, i) => ({ owner: "papote", command: `c${String(i)}`, keys: [] }));
    const before = callsOf("keys.set").length;
    await expect(setBindings(many)).rejects.toThrow(RangeError);
    expect(callsOf("keys.set")).toHaveLength(before);
  });

  it("levels: read again on hello once read, not before, for the workspace last asked", async () => {
    for (const h of fake.ready) h();
    expect(callsOf("settings.levels")).toHaveLength(0);
    const loading = loadLevels("dev");
    expect(loadLevels("dev")).toBe(loading);
    expect(callsOf("settings.levels")[0]?.params).toEqual({ scope: { workspace: "dev" } });
    callsOf("settings.levels")[0]?.resolve({ levels: [] });
    await loading;
    expect(levelsState.status).toBe("ready");
    expect(levelsState.workspace).toBe("dev");
    for (const h of fake.ready) h();
    expect(callsOf("settings.levels")).toHaveLength(2);
    expect(callsOf("settings.levels")[1]?.params).toEqual({ scope: { workspace: "dev" } });
  });

  it("levels: another workspace, or the template, is a read of its own", () => {
    const before = callsOf("settings.levels").length;
    void loadLevels("other");
    void loadLevels(null);
    const calls = callsOf("settings.levels").slice(before);
    expect(calls.map((c) => c.params)).toEqual([{ scope: { workspace: "other" } }, { scope: "template" }]);
  });

  it("workspace agents: listed again on hello, forgotten when the workspace is gone", async () => {
    loadWorkspaceAgents("dev");
    callsOf("conversation.choices").at(-1)?.resolve(options("dev-agent"));
    await settle();
    expect(workspaceAgents.dev?.[0]?.name).toBe("dev-agent");
    const before = callsOf("conversation.choices").length;
    for (const h of fake.ready) h();
    const asked = callsOf("conversation.choices").slice(before);
    expect(asked.map((c) => c.params)).toEqual([{}, { workspace: "dev" }]);
    asked[1]?.reject(new RpcFailure({ code: codes.notFound, message: "no such workspace" }));
    await settle();
    expect(workspaceAgents.dev).toBeUndefined();
  });
});
