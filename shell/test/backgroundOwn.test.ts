// What the shell declares in the background tray itself: the helper bound to the connection
// (state/backgroundTrack.ts) and the desktop app's update while it downloads (state/backgroundOwn.ts).

import type { UpdateState } from "@bindings/UpdateState";
import { createRoot, createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

const wire = vi.hoisted(() => ({
  calls: [] as { method: string; params: Record<string, unknown> }[],
  answer: (method: string): Promise<unknown> => Promise.resolve(method === "background.begin" ? { id: "bg_1" } : {}),
  ready: [] as (() => void)[],
}));
vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: Record<string, unknown>) => {
      wire.calls.push({ method, params });
      return wire.answer(method);
    },
    onReady: (handler: () => void) => {
      wire.ready.push(handler);
      return () => undefined;
    },
    onPluginInstalledChanged: () => () => undefined,
  },
  topics: { refresh: () => undefined },
  messageOf: (error: unknown) => String(error),
}));

import { RpcFailure, codes } from "../src/api/rpc";
import { downloadActivity, followDownload, startOwnBackground } from "../src/state/backgroundOwn";
import { beginBackground, trackBackground, type BackgroundChange, type OwnBackground } from "../src/state/backgroundTrack";
import { installPlan } from "../src/state/pluginInstall";
import { detectPrograms } from "../src/state/programs";
import { settle } from "./fakes";

const of = (method: string) => wire.calls.filter((c) => c.method === method).map((c) => c.params);

beforeEach(() => {
  wire.calls.length = 0;
  wire.answer = (method) => Promise.resolve(method === "background.begin" ? { id: "bg_1" } : {});
});

describe("the shell's helper", () => {
  it("declares the work on the connection while it runs, as the shell's own unless told", async () => {
    const result = await trackBackground("Looking for a plugin's programs", () => Promise.resolve(3), { workspace: "dev" });
    await settle();
    expect(result).toBe(3);
    expect(of("background.begin")).toEqual([{ label: "Looking for a plugin's programs", workspace: "dev" }]);
    expect(of("background.end")).toEqual([{ id: "bg_1" }]);
  });

  it("names the part, the detail, the estimate and the progress it is given; a null workspace is none", async () => {
    const handle = beginBackground("Downloading Papote 0.3.0", { workspace: null, part: "app", detail: "0 of 92 MB", estimate: { endAt: 5 }, progress: 0 });
    await settle();
    expect(of("background.begin")).toEqual([{ label: "Downloading Papote 0.3.0", part: "app", detail: "0 of 92 MB", estimate: { endAt: 5 }, progress: 0 }]);
    handle.update({ progress: 0.5 });
    await settle();
    expect(of("background.update")).toEqual([{ id: "bg_1", progress: 0.5 }]);
    handle.end();
  });

  it("never breaks the work: a refused declaration, and work that fails, pass through", async () => {
    wire.answer = () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "too many background activities at once" }));
    await expect(trackBackground("Installing a plugin", () => Promise.resolve("installed"))).resolves.toBe("installed");
    const failure = new Error("the plan expired");
    await expect(trackBackground("Installing a plugin", () => Promise.reject(failure))).rejects.toBe(failure);
    await settle();
    expect(of("background.end")).toEqual([]);
  });

  it("tells of a plugin's programs being looked for, in its workspace, and of a plugin being installed", async () => {
    wire.answer = (method) => {
      if (method === "background.begin") return Promise.resolve({ id: "bg_1" });
      return Promise.resolve(method === "plugin.detectPrograms" ? { programs: [] } : { plugin: "dice" });
    };
    await expect(detectPrograms("dev", "git")).resolves.toEqual([]);
    await expect(installPlan("plan_1")).resolves.toEqual({ plugin: "dice" });
    await settle();
    expect(of("background.begin")).toEqual([{ label: "Looking for a plugin's programs", workspace: "dev" }, { label: "Installing a plugin" }]);
    expect(of("plugin.detectPrograms")).toEqual([{ workspace: "dev", plugin: "git" }]);
    expect(of("plugin.install")).toEqual([{ planId: "plan_1" }]);
    expect(of("background.end")).toHaveLength(2);
  });
});

describe("the app's update while it downloads", () => {
  const downloading = (done: number, total: number | null, version = "0.3.0"): UpdateState => ({ kind: "downloading", version, done, total });

  it("is told with how far it is; nothing else of the update is an activity", () => {
    expect(downloadActivity(downloading(46 * 2 ** 20, 92 * 2 ** 20))).toEqual({ version: "0.3.0", label: "Downloading Papote 0.3.0", detail: "46 of 92 MB", progress: 0.5 });
    expect(downloadActivity(downloading(38 * 2 ** 20, null))).toEqual({ version: "0.3.0", label: "Downloading Papote 0.3.0", detail: "38 MB", progress: null });
    expect(downloadActivity(downloading(-5, 0))?.progress).toBeNull();
    expect(downloadActivity(downloading(200, 100))?.progress).toBe(1);
    expect(downloadActivity({ kind: "checking" })).toBeNull();
    expect(downloadActivity(undefined)).toBeNull();
  });

  it("begins with the download, follows it, and ends when it does or another version's begins", async () => {
    const log: string[] = [];
    const begin = (label: string, options: OwnBackground) => {
      log.push(`begin ${label} ${JSON.stringify(options)}`);
      return {
        update: (change: BackgroundChange) => { log.push(`update ${JSON.stringify(change)}`); },
        end: () => { log.push(`end ${label}`); },
      };
    };
    const [state, setState] = createSignal<UpdateState | undefined>(undefined);
    await createRoot(async (dispose) => {
      followDownload(state, begin);
      await settle();
      expect(log).toEqual([]);
      setState({ kind: "available", version: "0.3.0", notes: null, date: null });
      setState(downloading(0, null));
      await settle();
      setState(downloading(46 * 2 ** 20, 92 * 2 ** 20));
      await settle();
      setState(downloading(10, 20, "0.3.1"));
      await settle();
      setState({ kind: "ready", version: "0.3.1", notes: null });
      await settle();
      dispose();
    });
    expect(log).toEqual([
      'begin Downloading Papote 0.3.0 {"part":"app","detail":"0.0 MB"}',
      'update {"detail":"46 of 92 MB","progress":0.5}',
      "end Downloading Papote 0.3.0",
      'begin Downloading Papote 0.3.1 {"part":"app","detail":"0.0 of 0.0 MB","progress":0.5}',
      "end Downloading Papote 0.3.1",
    ]);
  });

  it("declares again what still runs each time the connection is ready, and starts once", async () => {
    startOwnBackground();
    startOwnBackground();
    expect(wire.ready).toHaveLength(1);
    const handle = beginBackground("Detecting providers");
    await settle();
    wire.ready[0]?.();
    await settle();
    expect(of("background.begin")).toEqual([{ label: "Detecting providers" }, { label: "Detecting providers" }]);
    handle.end();
  });
});
