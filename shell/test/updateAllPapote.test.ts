// Update all with Papote's own update (wiki: Updates and distribution › Updates and the policy,
// "Papote itself"): listed when the desktop app has one and the `updates` flag is on, run after
// every plugin install (failed or not) and after their toast, its failure said; the dialog's and
// the strip's words; where the step stands, read from the update store.

import type { UpdateStatus } from "@bindings/UpdateStatus";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { installed, offer, plan, planResult } from "./pluginUpdateFakes";
import { available, downloading, ready, status } from "./updateFakes";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const handlers = new Map<string, (params: unknown) => Promise<unknown>>();
  /** What happened, in order: each plugin install, then Papote's step. */
  const order: string[] = [];
  /** The toasts' texts when Papote's step began. */
  const toastsAtPapote: string[][] = [];
  const papote = {
    outcome: { kind: "dropped" } as unknown,
    toasts: (): string[] => [],
    /** The callback Update all gave Papote's step for what happens after a wait. */
    later: null as ((outcome: unknown) => void) | null,
  };
  return {
    calls,
    handlers,
    order,
    toastsAtPapote,
    papote,
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        if (method === "plugin.install") order.push(`install ${(params as { planId: string }).planId}`);
        const h = handlers.get(method);
        return h ? h(params) : Promise.reject(new Error(`no answer for ${method}`));
      },
      onPluginInstalledChanged: () => () => {},
      onPluginUpdatesChanged: () => () => {},
      onPluginSourcesChanged: () => () => {},
      onReady: () => () => {},
    },
  };
});

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  workspaces: { list: [] },
}));

// The app-update store's part of Update all: Papote's step records when it runs and answers the
// outcome the test sets. The direct tests of the real step (`runPapoteUpdate`) load it with
// `vi.importActual`, over the fake store and pre-flight below.
vi.mock("../src/state/updateClient", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({
    desktop: true,
    status: null,
    command: null as string | null,
    actionError: null as string | null,
    installWhenClear: false,
    installAfterDownload: false,
  });
  return { updates: { state, updateNow: () => Promise.resolve() }, setState };
});
vi.mock("../src/state/preflightWatch", async () => {
  const { createSignal } = await import("solid-js");
  const [kind, setKind] = createSignal("clear");
  return { preflightWatch: () => ({ kind: kind() }), setKind };
});
vi.mock("../src/state/papoteUpdateStep", () => ({
  papoteUpdate: () => null,
  runPapoteUpdate: (later?: (outcome: unknown) => void) => {
    fake.papote.later = later ?? null;
    fake.order.push("papote");
    fake.toastsAtPapote.push(fake.papote.toasts());
    return Promise.resolve(fake.papote.outcome);
  },
  openGeneral: () => {},
}));

const { takeFlags } = await import("../src/state/experimental");
takeFlags({ remoteMarketplace: true, updates: true });
const { cancelUpdateAll, confirmUpdateAll, startUpdateAll, updateBatch } = await import("../src/state/updateRun");
const { allConfirmLabel, allTitle, stripLine } = await import("../src/state/updateStrip");
const { papoteOutcome, papoteUpdateOf } = await import("../src/state/papoteUpdateItem");
const { toasts } = await import("../src/state/toasts");

const texts = () => toasts.list.map((t) => (t.kind === "view" ? t.view.text : ""));
fake.papote.toasts = texts;
const PAPOTE = { from: "0.2.0", to: "0.3.0" };

beforeEach(() => {
  fake.calls.length = 0;
  fake.order.length = 0;
  fake.toastsAtPapote.length = 0;
  fake.handlers.clear();
  fake.papote.outcome = { kind: "dropped" };
  cancelUpdateAll();
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

describe("Update all with Papote's own update", () => {
  it("installs every plugin first, then runs Papote's update", async () => {
    fake.handlers.set("plugin.sourcePlan", (params) => Promise.resolve(planResult(plan((params as { plugin: string }).plugin))));
    fake.handlers.set("plugin.install", (params) => Promise.resolve(installed((params as { planId: string }).planId.slice(5))));
    await startUpdateAll([offer("git"), offer("files")], (id) => id, PAPOTE);
    expect(updateBatch).toMatchObject({ phase: "confirm", papote: PAPOTE });
    expect(fake.order).toEqual([]);
    await confirmUpdateAll();
    expect(fake.order).toEqual(["install plan-git", "install plan-files", "papote"]);
    // The plugins' toast, with its Undo, is up before Papote restarts.
    expect(fake.toastsAtPapote).toEqual([["2 plugins updated"]]);
    expect(updateBatch.phase).toBe("idle");
  });

  it("runs Papote's update alone, with no plugin toast", async () => {
    await startUpdateAll([], (id) => id, PAPOTE);
    expect(updateBatch).toMatchObject({ phase: "confirm", items: [], papote: PAPOTE });
    await confirmUpdateAll();
    expect(fake.order).toEqual(["papote"]);
    expect(fake.calls.some((c) => c.method === "plugin.install")).toBe(false);
    expect(fake.toastsAtPapote).toEqual([[]]);
  });

  it("still runs Papote's update after a plugin failed, the failure told first", async () => {
    fake.handlers.set("plugin.sourcePlan", (params) => Promise.resolve(planResult(plan((params as { plugin: string }).plugin))));
    fake.handlers.set("plugin.install", (params) => {
      const { planId } = params as { planId: string };
      return planId === "plan-files" ? Promise.reject(new Error("disk full")) : Promise.resolve(installed(planId.slice(5)));
    });
    await startUpdateAll([offer("git"), offer("files")], (id) => id, PAPOTE);
    await confirmUpdateAll();
    expect(fake.order).toEqual(["install plan-git", "install plan-files", "papote"]);
    expect(fake.toastsAtPapote).toEqual([["1 updated; files failed: disk full"]]);
    // Undo covers the plugins only.
    const [toast] = toasts.list;
    if (toast?.kind !== "view") throw new Error("expected the Update all toast");
    expect(toast.view.action).toBe("Undo");
  });

  it("says Papote's failure as General does, the plugins' results left in place", async () => {
    fake.handlers.set("plugin.sourcePlan", (params) => Promise.resolve(planResult(plan((params as { plugin: string }).plugin))));
    fake.handlers.set("plugin.install", (params) => Promise.resolve(installed((params as { planId: string }).planId.slice(5))));
    fake.papote.outcome = { kind: "failed", message: "Downloading Papote 0.3.0 was stopped: offline" };
    await startUpdateAll([offer("git")], (id) => id, PAPOTE);
    await confirmUpdateAll();
    expect(texts()).toEqual(["1 plugin updated", "Papote could not be updated: Downloading Papote 0.3.0 was stopped: offline"]);
    expect(fake.calls.some((c) => c.method === "plugin.undoInstall")).toBe(false);
  });

  it("tells when the install waits for the working turns", async () => {
    fake.papote.outcome = { kind: "waiting" };
    await startUpdateAll([], (id) => id, PAPOTE);
    await confirmUpdateAll();
    expect(texts()).toEqual(["Papote 0.3.0 is downloaded: it installs and restarts once no conversation is working."]);
  });

  it("tells the failure of an install that waited, as an immediate failure", async () => {
    fake.papote.outcome = { kind: "waiting" };
    await startUpdateAll([], (id) => id, PAPOTE);
    await confirmUpdateAll();
    expect(texts()).toHaveLength(1);
    fake.papote.later?.({ kind: "failed", message: "Installing Papote's update failed: busy." });
    expect(texts()).toEqual([
      "Papote could not be updated: Installing Papote's update failed: busy.",
    ]);
  });

  it("tells nothing more when the install that waited starts or is ended elsewhere", async () => {
    fake.papote.outcome = { kind: "waiting" };
    await startUpdateAll([], (id) => id, PAPOTE);
    await confirmUpdateAll();
    expect(fake.papote.later).not.toBeNull();
    const before = texts();
    fake.papote.later?.({ kind: "dropped" });
    expect(texts()).toEqual(before);
  });

  it("leaves Papote out when it is not listed", async () => {
    fake.handlers.set("plugin.sourcePlan", (params) => Promise.resolve(planResult(plan((params as { plugin: string }).plugin))));
    fake.handlers.set("plugin.install", (params) => Promise.resolve(installed((params as { planId: string }).planId.slice(5))));
    await startUpdateAll([offer("git")], (id) => id);
    await confirmUpdateAll();
    expect(fake.order).toEqual(["install plan-git"]);
  });
});

describe("Papote's item and words", () => {
  it("is listed in the desktop app with the flag on, for an update it can download or install", () => {
    expect(papoteUpdateOf(true, true, available())).toEqual({ from: "0.2.0", to: "0.3.0" });
    expect(papoteUpdateOf(true, true, downloading(10))).toEqual({ from: "0.2.0", to: "0.3.0" });
    expect(papoteUpdateOf(true, true, ready())).toEqual({ from: "0.2.0", to: "0.3.0" });
    expect(papoteUpdateOf(true, false, available())).toBeNull();
    expect(papoteUpdateOf(false, true, available())).toBeNull();
    expect(papoteUpdateOf(true, true, null)).toBeNull();
    expect(papoteUpdateOf(true, true, status({ kind: "not-configured", message: "This build cannot update itself." }))).toBeNull();
    expect(papoteUpdateOf(true, true, status({ kind: "idle" }))).toBeNull();
  });

  it("titles and labels the dialog", () => {
    expect(allTitle(0, 0, true)).toBe("Update Papote?");
    expect(allConfirmLabel(0, true)).toBe("Update and restart");
    expect(allTitle(3, 0, true)).toBe("Update Papote and 3 plugins?");
    expect(allConfirmLabel(3, true)).toBe("Update 4");
    expect(allTitle(1, 0, true)).toBe("Update Papote and 1 plugin?");
    expect(allTitle(2, 0, false)).toBe("Update 2 plugins?");
    expect(allConfirmLabel(2, false)).toBe("Update 2");
  });

  it("lists Papote first in the strip", () => {
    const never = () => false;
    expect(stripLine([offer("git")], (id) => id, never, PAPOTE)).toBe("Papote 0.2.0 → 0.3.0, installed last, restarts Papote · git 1.0.0 → 1.1.0 · each plugin from the source it was installed from");
    expect(stripLine([], (id) => id, never, PAPOTE)).toBe("Papote 0.2.0 → 0.3.0 · restarts Papote · the plugins are up to date");
    expect(stripLine([], (id) => id, never, PAPOTE, false)).toBe("Papote 0.2.0 → 0.3.0 · restarts Papote");
  });
});

describe("where Papote's step stands", () => {
  const run = (s: UpdateStatus | null, over: Partial<{ command: string | null; actionError: string | null; installWhenClear: boolean; installAfterDownload: boolean }> = {}) => ({
    status: s,
    command: null,
    actionError: null,
    installWhenClear: false,
    installAfterDownload: false,
    ...over,
  });

  it("goes on while it downloads, waits for the pre-flight or installs", () => {
    expect(papoteOutcome(run(available(), { command: "download", installAfterDownload: true }), false)).toBeNull();
    expect(papoteOutcome(run(downloading(10), { installAfterDownload: true }), false)).toBeNull();
    expect(papoteOutcome(run(ready(), { installWhenClear: true }), false)).toBeNull();
    expect(papoteOutcome(run(ready(), { command: "install" }), false)).toBeNull();
  });

  it("fails with the error General shows: the status's, or the refused command's", () => {
    const stopped = status({ kind: "error", message: "Downloading Papote 0.3.0 was stopped: offline" });
    expect(papoteOutcome(run(stopped), false)).toEqual({ kind: "failed", message: "Downloading Papote 0.3.0 was stopped: offline" });
    expect(papoteOutcome(run(ready(), { actionError: "Installing Papote's update failed: busy." }), false)).toEqual({ kind: "failed", message: "Installing Papote's update failed: busy." });
    // Read once the command has ended.
    expect(papoteOutcome(run(ready(), { command: "install", actionError: "x" }), false)).toBeNull();
  });

  it("waits for the working turns, or was ended elsewhere", () => {
    expect(papoteOutcome(run(ready(), { installWhenClear: true }), true)).toEqual({ kind: "waiting" });
    expect(papoteOutcome(run(available()), false)).toEqual({ kind: "dropped" });
  });
});

describe("runPapoteUpdate, the real step", () => {
  type Step = typeof import("../src/state/papoteUpdateStep");
  const controls = async () => {
    const client = (await import("../src/state/updateClient")) as unknown as { setState: (patch: Record<string, unknown>) => void };
    const pf = (await import("../src/state/preflightWatch")) as unknown as { setKind: (k: string) => void };
    return { setState: client.setState, setKind: pf.setKind };
  };
  const flush = () => new Promise<void>((r) => { setTimeout(r, 0); });
  const readyState = { status: ready(), command: null, actionError: null, installWhenClear: true, installAfterDownload: false };

  it("reports the wait, then the failure of the install, once, and stops watching", async () => {
    const { runPapoteUpdate } = await vi.importActual<Step>("../src/state/papoteUpdateStep");
    const { setState, setKind } = await controls();
    setKind("running");
    setState(readyState);
    const later = vi.fn();
    expect(await runPapoteUpdate(later)).toEqual({ kind: "waiting" });
    setKind("clear");
    setState({ command: "install" });
    await flush();
    expect(later).not.toHaveBeenCalled();
    setState({ command: null, actionError: "Installing Papote's update failed: busy." });
    await flush();
    expect(later).toHaveBeenCalledTimes(1);
    expect(later).toHaveBeenCalledWith({ kind: "failed", message: "Installing Papote's update failed: busy." });
    // Settled: a later change is not heard.
    setState({ actionError: "another" });
    await flush();
    expect(later).toHaveBeenCalledTimes(1);
  });

  it("calls nothing when the install that waited starts", async () => {
    const { runPapoteUpdate } = await vi.importActual<Step>("../src/state/papoteUpdateStep");
    const { setState, setKind } = await controls();
    setKind("running");
    setState({ ...readyState, actionError: null });
    const later = vi.fn();
    expect(await runPapoteUpdate(later)).toEqual({ kind: "waiting" });
    setKind("clear");
    setState({ command: "install" });
    await flush();
    expect(later).not.toHaveBeenCalled();
  });

  it("stops at the wait without a callback", async () => {
    const { runPapoteUpdate } = await vi.importActual<Step>("../src/state/papoteUpdateStep");
    const { setState, setKind } = await controls();
    setKind("running");
    setState({ ...readyState, command: null, actionError: null });
    expect(await runPapoteUpdate()).toEqual({ kind: "waiting" });
  });
});
