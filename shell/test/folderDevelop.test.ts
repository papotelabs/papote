// "Use this folder while I develop it" (row 203 step 14): a saved local-folder source through
// `plugin.sourceAdd`, never `plugin.installPlan { mode: "develop" }`.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { source } from "./sourceFixtures";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const state = { answer: (): Promise<unknown> => Promise.reject(new Error("no answer")) };
  return {
    calls,
    state,
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        return state.answer();
      },
      onPluginSourcesChanged: () => () => {},
      onReady: () => () => {},
    },
  };
});

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

const { developFolder, developFolderAndTell, developText, folderName } = await import("../src/state/folderDevelop");
const { toasts } = await import("../src/state/toasts");

beforeEach(() => {
  fake.calls.length = 0;
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

describe("folderName", () => {
  it("is the last segment, whichever slash the path uses", () => {
    expect(folderName("C:\\work\\my-plugins")).toBe("my-plugins");
    expect(folderName("/home/me/plugins/")).toBe("plugins");
    expect(folderName("plugins")).toBe("plugins");
  });
});

describe("Use this folder while I develop it", () => {
  it("adds a local-folder source named after the folder, with no badge and no install plan", async () => {
    fake.state.answer = () => Promise.resolve({ ...source("my-plugins"), kind: "local-folder", name: "my-plugins" });
    const outcome = await developFolder("/home/me/my-plugins");
    expect(outcome.kind).toBe("added");
    expect(fake.calls).toEqual([{ method: "plugin.sourceAdd", params: { kind: "local-folder", name: "my-plugins", address: "/home/me/my-plugins" } }]);
    expect(fake.calls.some((c) => c.method === "plugin.installPlan")).toBe(false);
  });

  it("tells what came of it in a toast", async () => {
    fake.state.answer = () => Promise.resolve({ ...source("my-plugins"), kind: "local-folder", name: "my-plugins" });
    await developFolderAndTell("/home/me/my-plugins");
    const [toast] = toasts.list;
    if (toast?.kind !== "view") throw new Error("expected a toast");
    expect(toast.view).toMatchObject({ tone: "success" });
    expect(toast.view.text).toMatch(/^my-plugins is now a Local folder source/);
  });

  it("says a refusal, and a failure", async () => {
    fake.state.answer = () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "duplicate", data: { reason: "duplicate", id: "dev" } }));
    const refused = await developFolder("/home/me/dev");
    expect(refused.kind).toBe("refused");
    expect(developText(refused).tone).toBe("danger");
    fake.state.answer = () => Promise.reject(new Error("socket closed"));
    const failed = await developFolder("/home/me/dev");
    expect(developText(failed)).toEqual({ text: "Not added: socket closed", tone: "danger" });
  });
});
