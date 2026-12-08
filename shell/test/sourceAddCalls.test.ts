// Add a source's calls (state/sourceAddCalls.ts): a root read or its refusal in words, and an Add
// that saves, is refused (placed on the form) or fails otherwise.

import type { PluginSourceAddParams } from "@bindings/PluginSourceAddParams";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { source } from "./sourceFixtures";

const fake = vi.hoisted(() => ({
  calls: [] as { method: string; params: unknown }[],
  answer: (): Promise<unknown> => Promise.reject(new Error("no answer")),
}));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: unknown) => {
      fake.calls.push({ method, params });
      return fake.answer();
    },
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

const { addSource, probeSource } = await import("../src/state/sourceAddCalls");

const KEY = { kind: "company-copy" as const, address: "https://a.example", root: null };
const PARAMS: PluginSourceAddParams = { kind: "company-copy", name: "Acme", address: "https://a.example" };
const names = (id: string) => (id === "acme" ? "Acme internal" : id);

beforeEach(() => {
  fake.calls.length = 0;
});

describe("probeSource", () => {
  it("reads the root with the key's params", async () => {
    const result = { fingerprint: "aaaa", suggestion: null, badge: null, problem: null };
    fake.answer = () => Promise.resolve(result);
    expect(await probeSource(KEY)).toEqual({ kind: "read", result });
    expect(fake.calls).toEqual([{ method: "plugin.sourceProbe", params: { kind: "company-copy", address: "https://a.example" } }]);
  });

  it("says a refusal's own message, and any other failure's", async () => {
    fake.answer = () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "x", data: { reason: "source-unreachable", message: "timed out" } }));
    expect(await probeSource(KEY)).toEqual({ kind: "failed", text: "The root could not be read: timed out" });
    fake.answer = () => Promise.reject(new Error("socket closed"));
    expect(await probeSource(KEY)).toEqual({ kind: "failed", text: "The root could not be read: socket closed" });
  });
});

describe("addSource", () => {
  it("answers the saved source", async () => {
    const view = source("acme");
    fake.answer = () => Promise.resolve(view);
    expect(await addSource(PARAMS, names)).toEqual({ kind: "added", view });
    expect(fake.calls).toEqual([{ method: "plugin.sourceAdd", params: PARAMS }]);
  });

  it("places a refusal on the form, naming the source a duplicate is of", async () => {
    fake.answer = () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "x", data: { reason: "duplicate", id: "acme" } }));
    const outcome = await addSource(PARAMS, names);
    if (outcome.kind !== "refused") throw new Error(`expected a refusal, got ${outcome.kind}`);
    expect(outcome.placed.at).toBe("address");
    expect("text" in outcome.placed ? outcome.placed.text : "").toContain("Acme internal");
  });

  it("says another failure as one line", async () => {
    fake.answer = () => Promise.reject(new Error("socket closed"));
    expect(await addSource(PARAMS, names)).toEqual({ kind: "failed", text: "Not added: socket closed" });
  });
});
