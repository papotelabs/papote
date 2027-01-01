// @vitest-environment jsdom
// The New workspace dialog restored as the page starts (state/newWorkspaceFlow.ts): the starters'
// check refused while the server cannot answer yet stays "checking", runs once the connection is
// up, and the ticks kept come back; one that could not be checked is checked again when the Folder
// changes.

import type { PluginDetails } from "@bindings/PluginDetails";
import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { createNewWorkspaceFlow } from "../src/state/newWorkspaceFlow";
import { details } from "./starterFixtures";

const disconnected = () => new RpcFailure({ code: codes.disconnected, message: "not connected" });
const view = { focusField: () => undefined, focusStep: () => undefined, finish: () => undefined };
const deps = (readDetails: (id: string) => Promise<PluginDetails>, connected: () => boolean) => ({
  readDetails,
  connected,
  create: () => Promise.reject(new Error("unused")),
  explain: () => "",
  planAdd: () => Promise.reject(new Error("unused")),
  addPlugin: () => Promise.reject(new Error("unused")),
});
const settle = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });

describe("a New workspace dialog restored before the server answers", () => {
  it("checks the starters once the connection is up, with the kept ticks", async () => {
    const [up, setUp] = createSignal(false);
    const readDetails = vi.fn((id: string) => (up() ? Promise.resolve(details(id)) : Promise.reject(disconnected())));
    const { flow, dispose } = createRoot((d) => ({ flow: createNewWorkspaceFlow(deps(readDetails, up), view), dispose: d }));
    flow.open({ name: "Notes", folder: "C:\\repo", ticks: { dashboard: true, files: true, git: false, terminal: true } });
    await settle();
    expect(flow.rows().map((r) => r.state)).toEqual(["checking", "checking", "checking", "checking"]);
    setUp(true);
    await settle();
    expect(flow.rows().map((r) => [r.id, r.state, r.ticked])).toEqual([
      ["dashboard", "ready", true], ["files", "ready", true], ["git", "ready", false], ["terminal", "ready", true],
    ]);
    expect(flow.action()).toBe("continue");
    dispose();
  });

  it("pressed while no server answers, leaves the starters out rather than wait", async () => {
    const readDetails = vi.fn(() => Promise.reject(disconnected()));
    const { flow, dispose } = createRoot((d) => ({ flow: createNewWorkspaceFlow(deps(readDetails, () => false), view), dispose: d }));
    flow.open({ name: "Notes", folder: "", ticks: { dashboard: true, files: true, git: true, terminal: true } });
    await settle();
    await flow.submitForm();
    expect(flow.rows().every((r) => r.state === "unreadable")).toBe(true);
    expect(flow.phase()).toBe("idle");
    dispose();
  });

  it("pressed while a starter still waits though the server answers, asks it again rather than wait for ever", async () => {
    let refuse = true;
    const readDetails = vi.fn((id: string) => (refuse ? Promise.reject(disconnected()) : Promise.resolve(details(id))));
    const { flow, dispose } = createRoot((d) => ({ flow: createNewWorkspaceFlow(deps(readDetails, () => true), view), dispose: d }));
    flow.open({ name: "Notes", folder: "C:\\repo", ticks: { dashboard: true, files: true, git: true, terminal: true } });
    await settle();
    expect(flow.rows().every((r) => r.state === "checking")).toBe(true);
    refuse = false;
    await flow.submitForm();
    expect(flow.rows().every((r) => r.state === "ready")).toBe(true);
    expect(flow.step()).toBe("asks");
    dispose();
  });

  it("checks again one that could not be checked when the Folder changes", async () => {
    let fail = true;
    const readDetails = vi.fn((id: string) => (fail ? Promise.reject(new Error("boom")) : Promise.resolve(details(id))));
    const { flow, dispose } = createRoot((d) => ({ flow: createNewWorkspaceFlow(deps(readDetails, () => true), view), dispose: d }));
    flow.open(null);
    await settle();
    expect(flow.rows().every((r) => r.state === "unreadable")).toBe(true);
    fail = false;
    flow.setFolder("C:\\repo");
    await settle();
    expect(flow.rows().every((r) => r.state === "ready" && r.ticked)).toBe(true);
    dispose();
  });
});
