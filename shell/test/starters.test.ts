// The New workspace dialog's starter rows (state/starters.ts): which plugins need the workspace's
// folder (from what they ask, never by id), what a row shows while read, ready, off or missing,
// and the main button's choice.

import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { chosenDetails, loadingReads, mainAction, needsWorkspaceFolder, readFailure, settled, starterRow, type StarterRead } from "../src/state/starters";
import { details } from "./starterFixtures";

const ready = (id: string, over = {}): StarterRead => ({ status: "ready", details: details(id, over) });

describe("needsWorkspaceFolder", () => {
  it("is true for a wasm plugin with a ${workspace} root, or one under it, in any list", () => {
    expect(needsWorkspaceFolder(details("files"))).toBe(true);
    expect(needsWorkspaceFolder(details("git"))).toBe(true);
    const under = details("x", { permissions: { ...details("x").permissions, files: { read: [], write: [], cache: ["${workspace}/.cache"] } } });
    expect(needsWorkspaceFolder(under)).toBe(true);
  });

  it("is false for a native plugin, one without such a root, or a root that only starts alike", () => {
    expect(needsWorkspaceFolder(details("files", { backend: "native" }))).toBe(false);
    expect(needsWorkspaceFolder(details("x"))).toBe(false);
    const alike = details("x", { permissions: { ...details("x").permissions, files: { read: ["${workspaces}"], write: [], cache: [] } } });
    expect(needsWorkspaceFolder(alike)).toBe(false);
  });

  it("is true for the terminal capability, whose sessions start in the workspace's folder", () => {
    expect(needsWorkspaceFolder(details("terminal"))).toBe(true);
    expect(needsWorkspaceFolder(details("terminal", { backend: null }))).toBe(true);
  });
});

describe("starterRow", () => {
  it("shows the person's tick, disabled, while its details load", () => {
    expect(starterRow("git", { status: "loading" }, true, false)).toEqual({ id: "git", state: "checking", ticked: true, disabled: true });
    expect(starterRow("git", { status: "loading" }, false, true).ticked).toBe(false);
  });

  it("is off with its reason without a folder, ticked with one, and keeps an untick", () => {
    expect(starterRow("files", ready("files"), true, false)).toEqual({ id: "files", state: "needsFolder", ticked: false, disabled: true });
    expect(starterRow("files", ready("files"), true, true)).toEqual({ id: "files", state: "ready", ticked: true, disabled: false });
    expect(starterRow("files", ready("files"), false, true)).toEqual({ id: "files", state: "ready", ticked: false, disabled: false });
  });

  it("is off when not installed, unreadable, or requiring other plugins", () => {
    expect(starterRow("git", { status: "missing" }, true, true)).toMatchObject({ state: "missing", ticked: false, disabled: true });
    expect(starterRow("git", { status: "unreadable" }, true, true)).toMatchObject({ state: "unreadable", ticked: false });
    expect(starterRow("git", ready("git", { requires: [{ id: "files" }] as never }), true, true)).toMatchObject({ state: "needsOthers", ticked: false });
  });
});

describe("the rest", () => {
  it("reads a not-found failure as missing, anything else as unreadable", () => {
    expect(readFailure(new RpcFailure({ code: codes.notFound, message: "x" }))).toEqual({ status: "missing" });
    expect(readFailure(new RpcFailure({ code: codes.disconnected, message: "x" }))).toEqual({ status: "unreadable" });
    expect(readFailure(new Error("x"))).toEqual({ status: "unreadable" });
  });

  it("continues while any row is ticked, else creates", () => {
    const off = starterRow("files", ready("files"), true, false);
    const on = starterRow("files", ready("files"), true, true);
    expect(mainAction([off])).toBe("create");
    expect(mainAction([off, on])).toBe("continue");
    expect(mainAction([])).toBe("create");
  });

  it("settles once every read answered, and lists the ticked ready ones' details in order", () => {
    const reads = loadingReads();
    expect(settled(reads)).toBe(false);
    const all = { files: ready("files"), git: ready("git"), terminal: { status: "missing" } as StarterRead };
    expect(settled(all)).toBe(true);
    const rows = [starterRow("files", all.files, true, true), starterRow("git", all.git, false, true), starterRow("terminal", all.terminal, true, true)];
    expect(chosenDetails(rows, all).map((d) => d.id)).toEqual(["files"]);
  });
});
