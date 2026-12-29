// The workspace menu (Home's cards, the header's switcher): its state, its dialogs' calls and
// what they say of a failure, and the list it reads from the `workspaces` topic.

import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceEntry } from "@bindings/WorkspaceEntry";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { readWorkspaceDeleteRefusal } from "../src/api/errorData";
import { RpcFailure, codes } from "../src/api/rpc";
import type { TopicState } from "../src/api/topics";
import type { WorkspacesSnapshot } from "@bindings/WorkspacesSnapshot";
import { workspaceListOf } from "../src/state/workspaceList";
import { framedOf } from "../src/state/routes";
import {
  cleanName, conversationName, createWorkspaceMenuModel, deleteFailure, deleteParams, submitCreate, submitRename, trashOffer,
  workspaceLink,
  type Focusable,
} from "../src/state/workspaceMenu";

function ws(slug: string, name = slug): Workspace {
  return {
    slug,
    name,
    folder: null,
    avatar: null,
    settings: { maxStepsPerTurn: 100, maxCostPerTurn: 5, activityKeepDays: 30, activityMaxEntries: 10000, pluginIdleMinutes: 10, instructionsMaxBytes: 8192, readPageMaxBytes: 30000, ownWorkingFolderByDefault: true, commandTimeoutSeconds: 120, commandMaxOutputKib: 4096, commandResultLines: 200, commandResultChars: 30000, commandHeadLines: 60, commandReadLines: 400, commandTrimLines: 100, commandOutputsKeepDays: 30, commandOutputsMaxMib: 200, claudeStartSeconds: 60, claudeIdleMinutes: 10, claudeMaxProcesses: 4, claudeMaxMemoryMb: 4096, messageWaitMinutes: 10 },
  };
}

/** The same workspace as the `workspaces` topic holds it, with its plugins. */
function entry(slug: string, plugins: WorkspaceEntry["plugins"] = []): WorkspaceEntry {
  return { ...ws(slug), plugins };
}

/** An item focus can go back to, counting how often it did. */
function el(connected = true): Focusable & { focused: number } {
  const e = { isConnected: connected, focused: 0, focus: () => { e.focused += 1; } };
  return e;
}

const explain = (e: unknown) => (e instanceof Error ? e.message : "?");

describe("workspaceListOf", () => {
  const state = (workspaces: WorkspacesSnapshot["workspaces"] | undefined, status: TopicState<unknown>["status"] = "ready"): TopicState<WorkspacesSnapshot> => ({
    status, error: null, errorCode: null, data: workspaces === undefined ? undefined : { workspaces },
  });

  it("leaves deleted ones out and orders by slug, as workspace.list does", () => {
    const files = { id: "files", name: "Files", logo: "logo.svg" };
    const list = workspaceListOf(state({ zeta: entry("zeta"), "2024": entry("2024"), alpha: entry("alpha", [files]), gone: null }));
    expect(list.list.map((w) => w.slug)).toEqual(["2024", "alpha", "zeta"]);
    expect(list.list[1]?.plugins).toEqual([files]);
    expect(list.status).toBe("ready");
  });

  it("is empty while loading, and keeps the error", () => {
    expect(workspaceListOf(state(undefined, "loading"))).toEqual({ status: "loading", error: null, list: [] });
    const failed = workspaceListOf({ status: "error", error: "No.", errorCode: -1, data: undefined });
    expect(failed).toEqual({ status: "error", error: "No.", list: [] });
  });
});

describe("createWorkspaceMenuModel", () => {
  it("opens on a workspace, moves to a dialog, and gives focus back to the item on close", () => {
    createRoot((dispose) => {
      const m = createWorkspaceMenuModel<ReturnType<typeof el>>();
      const from = el();
      m.open({ slug: "dev", at: { x: 10, y: 20 }, from });
      expect(m.view()).toBe("menu");
      expect(m.target()?.slug).toBe("dev");
      m.show("rename");
      // The menu closes as its item is chosen: the dialog stays.
      m.menuClosed();
      expect(m.view()).toBe("rename");
      m.close();
      expect(m.view()).toBe("closed");
      expect(from.focused).toBe(1);
      // The target outlives the closing, so what closes stays mounted.
      expect(m.target()?.slug).toBe("dev");
      dispose();
    });
  });

  it("closes the menu itself on Escape or a press outside", () => {
    createRoot((dispose) => {
      const m = createWorkspaceMenuModel<ReturnType<typeof el>>();
      m.open({ slug: "dev", at: { x: 0, y: 0 }, from: el() });
      m.menuClosed();
      expect(m.view()).toBe("closed");
      dispose();
    });
  });

  it("gives focus to the fallback when the item has left the page (a deleted card)", () => {
    createRoot((dispose) => {
      const fallback = el();
      const m = createWorkspaceMenuModel<ReturnType<typeof el>>(() => fallback);
      const from = el(false);
      m.open({ slug: "dev", at: { x: 0, y: 0 }, from });
      m.show("delete");
      m.close();
      expect(from.focused).toBe(0);
      expect(fallback.focused).toBe(1);
      dispose();
    });
  });

  it("a second opening replaces the first target", () => {
    createRoot((dispose) => {
      const m = createWorkspaceMenuModel<ReturnType<typeof el>>();
      m.open({ slug: "a", at: { x: 0, y: 0 }, from: el() });
      m.open({ slug: "b", at: { x: 5, y: 5 }, from: el() });
      expect(m.target()).toMatchObject({ slug: "b", at: { x: 5, y: 5 } });
      expect(m.view()).toBe("menu");
      dispose();
    });
  });
});

describe("the menu's places", () => {
  it("copies the whole address of the workspace", () => {
    expect(workspaceLink("http://127.0.0.1:1430", "/w/dev")).toBe("http://127.0.0.1:1430/w/dev");
  });

  it("knows the workspace a page frames: its pages or its Settings frame", () => {
    expect(framedOf({ name: "workspace", slug: "dev", tab: null, path: [] }, null)).toBe("dev");
    expect(framedOf({ name: "workspace", slug: "other", tab: null, path: [] }, "dev")).toBe("other");
    expect(framedOf({ name: "settings", category: "workspace", page: "folder", plugin: null }, "dev")).toBe("dev");
    expect(framedOf({ name: "home" }, "dev")).toBeNull();
  });
});

describe("Rename", () => {
  it("refuses an empty or blank name before any call", async () => {
    const rename = vi.fn();
    expect(await submitRename("dev", "   ", rename, explain)).toEqual({ kind: "invalid", error: "Give it a name." });
    expect(rename).not.toHaveBeenCalled();
    expect(cleanName("  Dev  ")).toBe("Dev");
  });

  it("sends the trimmed name and answers the workspace", async () => {
    const rename = vi.fn((slug: string, name: string) => Promise.resolve(ws(slug, name)));
    const outcome = await submitRename("dev", "  Bistro ", rename, explain);
    expect(rename).toHaveBeenCalledWith("dev", "Bistro");
    expect(outcome).toEqual({ kind: "done", value: ws("dev", "Bistro") });
  });

  it("says the server's refusal as it is", async () => {
    const rename = () => Promise.reject(new RpcFailure({ code: codes.notFound, message: "No such workspace." }));
    expect(await submitRename("x", "Y", rename, explain)).toEqual({ kind: "failed", error: "No such workspace." });
  });
});

describe("New workspace", () => {
  it("sends no folder when none is typed, and the trimmed one when one is", async () => {
    const create = vi.fn((name: string) => Promise.resolve(ws("mon-cafe", name)));
    await submitCreate(" Mon Café ", "   ", create, explain);
    expect(create).toHaveBeenLastCalledWith("Mon Café", null);
    await submitCreate("Mon Café", "  C:\\work  ", create, explain);
    expect(create).toHaveBeenLastCalledWith("Mon Café", "C:\\work");
  });

  it("refuses an empty name, and says a refused folder as the server does", async () => {
    const create = vi.fn(() => Promise.reject(new RpcFailure({ code: codes.invalidParams, message: "Give the folder's full path." })));
    expect((await submitCreate("", "/x", create, explain)).kind).toBe("invalid");
    expect(create).not.toHaveBeenCalled();
    expect(await submitCreate("X", "rel", create, explain)).toEqual({ kind: "failed", error: "Give the folder's full path." });
  });

  it("names the field the server refused when it says which", async () => {
    const create = vi.fn(() => Promise.reject(new RpcFailure({ code: codes.invalidParams, message: "Give the folder's full path.", data: { field: "folder" } })));
    expect(await submitCreate("X", "rel", create, explain)).toEqual({ kind: "refused", field: "folder", error: "Give the folder's full path." });
  });
});

describe("Delete", () => {
  const conversations: Record<string, Conversation | null> = {
    c_1: { title: "Fix the build" } as Conversation,
    c_2: { title: "  " } as Conversation,
  };
  const nameOf = (id: string) => conversationName(id, conversations);

  it("names the conversations still running there", () => {
    const one = new RpcFailure({ code: codes.conflict, message: "running", data: { reason: "running", conversations: ["c_1"] } });
    expect(deleteFailure(one, nameOf, explain)).toBe(
      "It cannot be deleted while 1 of its conversations is working or waiting for you: Fix the build. Stop or answer it first.",
    );
    const two = new RpcFailure({ code: codes.conflict, message: "running", data: { reason: "running", conversations: ["c_1", "c_2", "c_9"] } });
    expect(deleteFailure(two, nameOf, explain)).toContain("3 of its conversations are working");
    expect(deleteFailure(two, nameOf, explain)).toContain("Fix the build, Untitled conversation, and Untitled conversation");
  });

  it("says a plugin change under way, and anything else as the server does", () => {
    expect(deleteFailure(new RpcFailure({ code: codes.busy, message: "busy" }), nameOf, explain)).toBe(
      "A plugin is being added or removed there. Try again once it is done.",
    );
    expect(deleteFailure(new RpcFailure({ code: codes.conflict, message: "Other conflict." }), nameOf, explain)).toBe("Other conflict.");
    expect(deleteFailure(new Error("Lost."), nameOf, explain)).toBe("Lost.");
  });

  it("offers to trash the folder only when the workspace has one", () => {
    expect(trashOffer(ws("dev"), "Windows")).toBeNull();
    expect(trashOffer({ ...ws("dev"), folder: "" }, "Windows")).toBeNull();
    expect(trashOffer({ ...ws("dev"), folder: "C:\\work\\dev" }, "Windows")).toEqual({
      label: "Also move its folder to the Recycle Bin", folder: "C:\\work\\dev",
    });
    expect(trashOffer({ ...ws("dev"), folder: "/w" }, "macOS")?.label).toBe("Also move its folder to the Trash");
    expect(trashOffer({ ...ws("dev"), folder: "/w" }, null)?.label).toBe("Also move its folder to the trash");
  });

  it("sends deleteFolder only when the box is ticked", () => {
    expect(deleteParams("dev", false)).toEqual({ workspace: "dev" });
    expect(deleteParams("dev", true)).toEqual({ workspace: "dev", deleteFolder: true });
  });

  it("says the trash's refusal, and that the workspace was kept", () => {
    const refused = new RpcFailure({ code: codes.conflict, message: "folder", data: { reason: "folder", message: "The drive has no Recycle Bin." } });
    expect(deleteFailure(refused, nameOf, explain, "Windows")).toBe(
      "Could not move the folder to the Recycle Bin: The drive has no Recycle Bin. The workspace was not deleted.",
    );
    expect(deleteFailure(refused, nameOf, explain, "Linux")).toContain("to the Trash: ");
  });

  it("reads the refusal's data as untrusted", () => {
    expect(readWorkspaceDeleteRefusal({ reason: "folder", message: "No trash." })).toEqual({ reason: "folder", message: "No trash." });
    expect(readWorkspaceDeleteRefusal({ reason: "folder", message: 3 })).toBeNull();
    expect(readWorkspaceDeleteRefusal({ reason: "running", conversations: ["c_1", 5, "", "c_2"] })).toEqual({ reason: "running", conversations: ["c_1", "c_2"] });
    expect(readWorkspaceDeleteRefusal({ reason: "running" })).toEqual({ reason: "running", conversations: [] });
    for (const data of [null, "running", {}, { reason: "other", conversations: [] }]) expect(readWorkspaceDeleteRefusal(data)).toBeNull();
  });
});
