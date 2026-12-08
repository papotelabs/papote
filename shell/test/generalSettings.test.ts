// Settings › General › New workspaces: what Save and Use default send through `general.set`, the
// server's refusal kept as it said it, and the `general.changed` reader.

import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import { describe, expect, it } from "vitest";
import { generalChangedOf } from "../src/api/generalWire";
import { RpcFailure, codes } from "../src/api/rpc";
import { parseIncoming } from "../src/api/incomingWire";
import { canUseDefault, defaultPlaceholder, fieldText, folderToSave, saveNewWorkspaces } from "../src/state/generalSettings";

function recorder(fail?: RpcFailure) {
  const sent: (string | null)[] = [];
  const request = (folder: string | null): Promise<GeneralSettingsView> => {
    sent.push(folder);
    if (fail) return Promise.reject(fail);
    return Promise.resolve({ newWorkspacesFolder: folder, defaultNewWorkspacesFolder: "C:\\Users\\you\\Papote" });
  };
  return { sent, request };
}

describe("folderToSave", () => {
  it("trims a typed path", () => {
    expect(folderToSave("  C:\\work ", null)).toEqual({ ok: true, folder: "C:\\work" });
  });
  it("has nothing to send for the saved folder", () => {
    expect(folderToSave(null, "C:\\work")).toEqual({ ok: true, folder: null });
  });
  it("refuses a blank field", () => {
    expect(folderToSave("   ", "C:\\work").ok).toBe(false);
    expect(folderToSave(null, null).ok).toBe(false);
  });
});

describe("the field", () => {
  it("shows what is typed, else the saved folder, else nothing", () => {
    expect(fieldText("x", "y")).toBe("x");
    expect(fieldText(null, "y")).toBe("y");
    expect(fieldText(null, null)).toBe("");
  });
  it("shows the default as placeholder, a hint when the home folder is unknown", () => {
    expect(defaultPlaceholder({ newWorkspacesFolder: null, defaultNewWorkspacesFolder: "/home/a/Papote" })).toBe("/home/a/Papote");
    expect(defaultPlaceholder({ newWorkspacesFolder: null, defaultNewWorkspacesFolder: null })).toBe("~/Papote");
    expect(defaultPlaceholder(null)).toBe("~/Papote");
  });
  it("offers Use default only when a folder is saved", () => {
    expect(canUseDefault(null)).toBe(false);
    expect(canUseDefault("C:\\work")).toBe(true);
  });
});

describe("saveNewWorkspaces", () => {
  it("sends the typed path", async () => {
    const r = recorder();
    expect(await saveNewWorkspaces("D:\\ws", null, false, r.request)).toEqual({ kind: "saved", folder: "D:\\ws" });
    expect(r.sent).toEqual(["D:\\ws"]);
  });
  it("sends null for Use default", async () => {
    const r = recorder();
    expect(await saveNewWorkspaces(null, "D:\\ws", true, r.request)).toEqual({ kind: "saved", folder: null });
    expect(r.sent).toEqual([null]);
  });
  it("sends nothing when nothing changed", async () => {
    const r = recorder();
    expect(await saveNewWorkspaces(null, "D:\\ws", false, r.request)).toEqual({ kind: "unchanged" });
    expect(await saveNewWorkspaces(null, null, true, r.request)).toEqual({ kind: "unchanged" });
    expect(r.sent).toEqual([]);
  });
  it("sends nothing for a blank field", async () => {
    const r = recorder();
    expect((await saveNewWorkspaces("  ", null, false, r.request)).kind).toBe("invalid");
    expect(r.sent).toEqual([]);
  });
  it("keeps the server's refusal as it said it", async () => {
    const r = recorder(new RpcFailure({ code: codes.invalidParams, message: "The folder must be an absolute path." }));
    expect(await saveNewWorkspaces("rel", null, false, r.request)).toEqual({
      kind: "failed",
      message: "The folder must be an absolute path.",
    });
  });
});

describe("general.changed", () => {
  it("reads the view", () => {
    expect(generalChangedOf({ newWorkspacesFolder: "D:\\ws", defaultNewWorkspacesFolder: null })).toEqual({
      newWorkspacesFolder: "D:\\ws",
      defaultNewWorkspacesFolder: null,
    });
  });
  it("drops anything that is not a view", () => {
    expect(generalChangedOf({ newWorkspacesFolder: 3 })).toBeNull();
    expect(generalChangedOf("x")).toBeNull();
    expect(generalChangedOf(null)).toBeNull();
  });
  it("arrives as a general-changed message", () => {
    const text = JSON.stringify({ jsonrpc: "2.0", method: "general.changed", params: { newWorkspacesFolder: null, defaultNewWorkspacesFolder: "/h/Papote" } });
    expect(parseIncoming(text)).toEqual({ kind: "general-changed", view: { newWorkspacesFolder: null, defaultNewWorkspacesFolder: "/h/Papote" } });
  });
});
