// A folder setting in whole-machine scope (state/folderSetting.ts): which settings are, how a
// `-32002` refusal reads, and the save that asks for the grant then resends with `grant: true`.

import type { SettingSchema } from "@bindings/SettingSchema";
import type { SettingsPage } from "@bindings/SettingsPage";
import { describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { grantAskOf, isMachineFolder, saveSetting, settingsRefusalOf } from "../src/state/folderSetting";

const folder: SettingSchema = { type: "string", format: "path", pathMode: "folder", pathScope: "absolute", pathAccess: "write" };
const inWorkspace: SettingSchema = { type: "string", format: "path" };
const page = {} as SettingsPage;
const refused = (data: unknown, code: number = codes.conflict) => new RpcFailure({ code, message: "refused", data });
const needsGrant = refused({ reason: "needs-grant", item: "files.write:c:/users/ben/repos", size: "large" });

describe("machine folders", () => {
  it("is a path setting whose scope is absolute", () => {
    expect(isMachineFolder(folder)).toBe(true);
    expect(isMachineFolder(inWorkspace)).toBe(false);
    expect(isMachineFolder({ type: "string", pathScope: "absolute" })).toBe(false);
  });

  it("reads a -32002 refusal's data, and nothing else", () => {
    expect(settingsRefusalOf(needsGrant)).toEqual({ reason: "needs-grant", item: "files.write:c:/users/ben/repos", size: "large" });
    expect(settingsRefusalOf(refused({ reason: "blocked" }))).toEqual({ reason: "blocked" });
    expect(settingsRefusalOf(refused({ reason: "needs-grant" }, codes.invalidParams))).toBeNull();
    expect(settingsRefusalOf(refused({ reason: "other" }))).toBeNull();
    expect(settingsRefusalOf(new Error("x"))).toBeNull();
  });

  it("asks for a folder's item, its size the largest when the server gave none", () => {
    expect(grantAskOf(settingsRefusalOf(needsGrant))).toEqual({ item: "files.write:c:/users/ben/repos", size: "large", access: "write", folder: "c:/users/ben/repos" });
    expect(grantAskOf({ reason: "needs-grant", item: "files.read:/home/ben/notes" })).toEqual({ item: "files.read:/home/ben/notes", size: "large", access: "read", folder: "/home/ben/notes" });
    expect(grantAskOf({ reason: "needs-grant", item: "network:example.com" })).toBeNull();
    expect(grantAskOf({ reason: "blocked", item: "files.read:/x" })).toBeNull();
  });
});

describe("saveSetting", () => {
  it("saves at once when no grant is needed", async () => {
    const send = vi.fn<(grant: boolean) => Promise<SettingsPage>>(() => Promise.resolve(page));
    const confirm = vi.fn(() => Promise.resolve(true));
    await expect(saveSetting(folder, send, confirm)).resolves.toEqual({ status: "saved", page, granted: false });
    expect(send).toHaveBeenCalledTimes(1);
    expect(confirm).not.toHaveBeenCalled();
  });

  it("asks on needs-grant, then resends the same call with grant", async () => {
    const send = vi.fn((grant: boolean) => (grant ? Promise.resolve(page) : Promise.reject(needsGrant)));
    const confirm = vi.fn(() => Promise.resolve(true));
    await expect(saveSetting(folder, send, confirm)).resolves.toEqual({ status: "saved", page, granted: true });
    expect(confirm).toHaveBeenCalledWith({ item: "files.write:c:/users/ben/repos", size: "large", access: "write", folder: "c:/users/ben/repos" });
    expect(send.mock.calls).toEqual([[false], [true]]);
  });

  it("sends nothing more when the person declines", async () => {
    const send = vi.fn<(grant: boolean) => Promise<SettingsPage>>(() => Promise.reject(needsGrant));
    await expect(saveSetting(folder, send, () => Promise.resolve(false))).resolves.toEqual({ status: "declined" });
    expect(send).toHaveBeenCalledTimes(1);
  });

  it("throws any other refusal as it came, and never asks for a setting kept in the file", async () => {
    const blocked = refused({ reason: "blocked" });
    await expect(saveSetting(folder, () => Promise.reject(blocked), () => Promise.resolve(true))).rejects.toBe(blocked);
    const confirm = vi.fn(() => Promise.resolve(true));
    await expect(saveSetting(inWorkspace, () => Promise.reject(needsGrant), confirm)).rejects.toBe(needsGrant);
    expect(confirm).not.toHaveBeenCalled();
  });
});
