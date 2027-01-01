// @vitest-environment jsdom
// A machine folder typed on a plugin's page, then the page moved to another workspace (or closed):
// the server's `needs-grant` comes for the workspace it was typed for. The grant dialog must not
// open in the page now drawn (it would name that workspace, while yes grants in the old one): the
// save is declined and said in a toast naming the workspace it was for.

import type { SettingSchema } from "@bindings/SettingSchema";
import { createRoot, createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import type { FolderGrantAsk } from "../src/state/folderSetting";

const savePluginSetting = vi.hoisted(() => vi.fn<(workspace: string, plugin: string, key: string, value: unknown, grant?: boolean) => Promise<unknown>>());
vi.mock("../src/state/plugins", async (importOriginal) => ({ ...(await importOriginal<object>()), savePluginSetting }));
const lostToast = vi.hoisted(() => vi.fn<(id: string, text: string, reason: string) => void>());
vi.mock("../src/ui/settings/SaveStatus", async (importOriginal) => ({ ...(await importOriginal<object>()), lostToast }));

import { createPluginSaves, type PluginPlace } from "../src/ui/settings/pluginSettingSaves";

const schema = { dir: { type: "string", title: "Data", format: "path", pathScope: "absolute" } as SettingSchema };
const place = (workspace: string): PluginPlace => ({
  workspace, workspaceName: workspace.toUpperCase(), plugin: "files", pluginName: "Files", schema, values: {},
});
const needsGrant = () => new RpcFailure({
  code: codes.conflict,
  message: "needs grant",
  data: { reason: "needs-grant", item: String.raw`files.read:C:\data`, size: "medium" },
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  savePluginSetting.mockReset();
  lostToast.mockReset();
});

/** A page of workspace `a`, its saves refused `needs-grant` through a promise settled from outside. */
function setup() {
  let reject: (reason: unknown) => void = () => undefined;
  const refusal = { promise: new Promise<never>((_, r) => { reject = r; }), reject: (reason: unknown) => { reject(reason); } };
  savePluginSetting.mockImplementationOnce(() => refusal.promise);
  const confirmGrant = vi.fn<(ask: FolderGrantAsk, place?: PluginPlace) => Promise<boolean>>(() => Promise.resolve(false));
  const [current, setCurrent] = createSignal(place("a"));
  const saves = createRoot((d) => {
    dispose = d;
    return createPluginSaves({ place: current, confirmGrant, answered: () => undefined, onPlace: () => undefined });
  });
  const refuse = async () => {
    await vi.waitFor(() => { expect(savePluginSetting).toHaveBeenCalledTimes(1); });
    refusal.reject(needsGrant());
    await vi.waitFor(() => { expect(confirmGrant.mock.calls.length + lostToast.mock.calls.length).toBeGreaterThan(0); });
  };
  return { saves, confirmGrant, setCurrent, refuse };
}

describe("a folder grant asked after the page moved on", () => {
  it("is not asked in the next workspace, and is said in a toast naming the old one", async () => {
    const { saves, confirmGrant, setCurrent, refuse } = setup();
    saves.note("dir", String.raw`C:\data`);
    setCurrent(place("b"));
    await refuse();
    expect(confirmGrant).not.toHaveBeenCalled();
    expect(lostToast).toHaveBeenCalledTimes(1);
    expect(lostToast.mock.calls[0]?.[0]).toContain("a:");
  });

  it("is not asked once the page is closed, and is said in a toast", async () => {
    const { saves, confirmGrant, refuse } = setup();
    saves.note("dir", String.raw`C:\data`);
    dispose?.();
    dispose = undefined;
    await refuse();
    expect(confirmGrant).not.toHaveBeenCalled();
    expect(lostToast).toHaveBeenCalledTimes(1);
    expect(lostToast.mock.calls[0]?.[0]).toContain("a:");
  });

  it("is asked, with the place it was typed for, while the page stays", async () => {
    const { saves, confirmGrant, refuse } = setup();
    saves.note("dir", String.raw`C:\data`);
    saves.commit("dir");
    await refuse();
    expect(confirmGrant).toHaveBeenCalledTimes(1);
    expect(confirmGrant.mock.calls[0]?.[0]).toMatchObject({ item: String.raw`files.read:C:\data`, folder: String.raw`C:\data` });
    expect(confirmGrant.mock.calls[0]?.[1]?.workspace).toBe("a");
    expect(lostToast).not.toHaveBeenCalled();
  });
});
