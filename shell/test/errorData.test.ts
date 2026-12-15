// The error data readers: typed from bindings/, but read as untrusted wire data.
import { describe, expect, it } from "vitest";
import { addErrorText } from "../src/state/attach";
import { MAX_REFS, MAX_TEXT, conflictReason, isPlanChanged, readNotFound, readPluginError, readRef, readRefusal, readUnavailable } from "../src/api/errorData";
import { RpcFailure, codes } from "../src/api/rpc";

const D = { id: "demo", name: "Demo" };

describe("readRefusal", () => {
  it("reads every rule in full", () => {
    expect(readRefusal({ reason: "already-added", plugin: D, plugins: [] })).toEqual({ reason: "already-added", plugin: D, plugins: [] });
    expect(readRefusal({ reason: "changed", plugin: D, plugins: [] })?.reason).toBe("changed");
    expect(readRefusal({ reason: "conflict", plugin: D, with: { id: "wiki" }, plugins: ["demo", "wiki"] })).toEqual({
      reason: "conflict", plugin: D, with: { id: "wiki" }, plugins: ["demo", "wiki"],
    });
    expect(readRefusal({ reason: "required-by", plugin: D, by: [{ id: "a", name: "A" }], plugins: ["a"] })).toEqual({
      reason: "required-by", plugin: D, by: [{ id: "a", name: "A" }], plugins: ["a"],
    });
    expect(readRefusal({
      reason: "requirement", plugin: D, requires: { id: "x" }, range: "^1", cause: { kind: "wrong-version", found: "0.9.0", wanted: "^1" }, plugins: ["x"],
    })).toEqual({
      reason: "requirement", plugin: D, requires: { id: "x" }, range: "^1", cause: { kind: "wrong-version", found: "0.9.0", wanted: "^1" }, plugins: ["x"],
    });
  });

  it("refuses what is not one of the rules in full", () => {
    for (const data of [
      null, "text", 5, [], {},
      { reason: "toString", plugin: D },
      { reason: "already-added" },
      { reason: "already-added", plugin: { id: "" } },
      { reason: "already-added", plugin: { id: 5 } },
      { reason: "conflict", plugin: D },
      { reason: "required-by", plugin: D, by: "a" },
      { reason: "required-by", plugin: D, by: [{ id: "a" }, null] },
      { reason: "requirement", plugin: D, requires: { id: "x" }, range: "^1", cause: { kind: "wrong-version", found: 1, wanted: "^1" } },
      { reason: "requirement", plugin: D, requires: { id: "x" }, range: "^1", cause: { kind: "other" } },
      { reason: "requirement", plugin: D, requires: { id: "x" }, cause: { kind: "missing" } },
    ]) {
      expect(readRefusal(data)).toBeNull();
    }
  });

  it("keeps lists and texts short, and drops a blank or odd name", () => {
    const by = Array.from({ length: 50 }, (_, i) => ({ id: `p${i}` }));
    const r = readRefusal({ reason: "required-by", plugin: { id: "x".repeat(1000), name: "  " }, by, plugins: [1, "a", null] });
    expect(r?.reason === "required-by" ? r.by.length : -1).toBe(MAX_REFS);
    expect(r?.plugin).toEqual({ id: "x".repeat(MAX_TEXT) });
    expect(r?.plugins).toEqual(["a"]);
    expect(readRef({ id: "a", name: { evil: true } })).toEqual({ id: "a" });
    expect(readRef({ id: "a", name: " A " })).toEqual({ id: "a", name: "A" });
  });
});

describe("the other data", () => {
  it("reads NotFoundData, PluginUnavailableData and PluginErrorData", () => {
    expect(readNotFound({ reason: "unknown-card" })).toBe("unknown-card");
    expect(readNotFound({ reason: "unknown-plugin" })).toBe("unknown-plugin");
    expect(readNotFound({ reason: "constructor" })).toBeNull();
    expect(readNotFound(null)).toBeNull();
    expect(readUnavailable({ reason: "timeout" })).toBe("timeout");
    expect(readUnavailable({ reason: "gone" })).toBeNull();
    expect(readPluginError({ code: -32602, message: "bad" })).toEqual({ code: -32602, message: "bad" });
    expect(readPluginError({ code: "x", message: "bad" })).toBeNull();
    expect(readPluginError({ code: Number.NaN, message: "bad" })).toBeNull();
    expect(readPluginError({ code: 1 })).toBeNull();
  });

  it("knows a stale plan's refusal", () => {
    expect(isPlanChanged(new RpcFailure({ code: codes.conflict, message: "", data: { reason: "changed", plugin: D, plugins: [] } }))).toBe(true);
    expect(isPlanChanged(new RpcFailure({ code: codes.conflict, message: "", data: { reason: "already-added", plugin: D, plugins: [] } }))).toBe(false);
    expect(isPlanChanged(new RpcFailure({ code: codes.notFound, message: "", data: { reason: "changed", plugin: D, plugins: [] } }))).toBe(false);
    expect(isPlanChanged(new Error("changed"))).toBe(false);
  });
});

describe("conflictReason", () => {
  const conflict = (data: unknown, message = "conversation c1 has ended") => new RpcFailure({ code: codes.conflict, message, data });
  it("reads ConflictData's reason, not the message", () => {
    expect(conflictReason(conflict({ reason: "ended" }, "anything at all"))).toBe("ended");
    expect(conflictReason(conflict(undefined))).toBeNull();
    expect(conflictReason(conflict({ reason: "gone" }))).toBeNull();
    expect(conflictReason(new RpcFailure({ code: codes.busy, message: "x", data: { reason: "ended" } }))).toBeNull();
    expect(conflictReason(new Error("ended"))).toBeNull();
  });

  it("reads an automation's stale hash, on a conflict alone", () => {
    expect(conflictReason(conflict({ reason: "changed-since-shown" }, "the automation changed"))).toBe("changed-since-shown");
    expect(conflictReason(new RpcFailure({ code: codes.notFound, message: "x", data: { reason: "changed-since-shown" } }))).toBeNull();
    expect(conflictReason(conflict({ reason: "changed" }))).toBeNull();
  });

  it("says an image refused on an ended conversation in the shell's words, another conflict in the server's", () => {
    expect(addErrorText(conflict({ reason: "ended" }, "conflict: ended"))).toBe("This conversation has ended.");
    expect(addErrorText(conflict(undefined, "already sent"))).toBe("already sent");
  });
});
