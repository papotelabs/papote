import type { PluginPermissions } from "@bindings/PluginPermissions";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { hostValues, revokeErrorText, revokePayload } from "../src/state/pluginRevoke";

const grant: PluginPermissions = {
  files: { read: ["$WORKSPACE"], write: ["$HOME/x"], cache: ["$CACHE/g"] },
  programs: { always: ["git>=2.40"], detect: ["node"] },
  network: ["https://a.test"],
  embed: ["http://localhost:*"],
  secrets: [{ id: "tok", label: "Token", description: "why" }],
  host: ["clipboard.write"],
};
const empty: PluginPermissions = {
  files: { read: [], write: [], cache: [] },
  programs: { always: [], detect: [] },
  network: [],
  embed: [],
  secrets: [],
  host: [],
};

describe("revokePayload", () => {
  it("puts one entry in its own list, every other list empty", () => {
    expect(revokePayload({ key: "files.read", value: "$WORKSPACE" }, grant)).toEqual({ ...empty, files: { read: ["$WORKSPACE"], write: [], cache: [] } });
    expect(revokePayload({ key: "files.write", value: "$HOME/x" }, grant)?.files.write).toEqual(["$HOME/x"]);
    expect(revokePayload({ key: "files.cache", value: "$CACHE/g" }, grant)?.files.cache).toEqual(["$CACHE/g"]);
    expect(revokePayload({ key: "network", value: "https://a.test" }, grant)?.network).toEqual(["https://a.test"]);
    expect(revokePayload({ key: "embed", value: "http://localhost:*" }, grant)?.embed).toEqual(["http://localhost:*"]);
  });
  it("keeps a program's whole entry in the list it is under", () => {
    expect(revokePayload({ key: "programs.always", value: "git>=2.40" }, grant)?.programs).toEqual({ always: ["git>=2.40"], detect: [] });
    expect(revokePayload({ key: "programs.detect", value: "node" }, grant)?.programs).toEqual({ always: [], detect: ["node"] });
  });
  it("sends a secret by its id with the grant's own entry", () => {
    expect(revokePayload({ key: "secret:tok", value: "tok" }, grant)?.secrets).toEqual([{ id: "tok", label: "Token", description: "why" }]);
    expect(revokePayload({ key: "secret:zz", value: "zz" }, grant)?.secrets).toEqual([{ id: "zz", label: "", description: "" }]);
  });
  it("sends a host capability by its value, and refuses an unknown one", () => {
    expect(revokePayload({ key: "host", value: "clipboard.write" }, grant)?.host).toEqual(["clipboard.write"]);
    expect(revokePayload({ key: "host", value: "nope" }, grant)).toBeNull();
    expect(revokePayload({ key: "unknown", value: "x" }, grant)).toBeNull();
  });
  it("lists host capabilities, an absent list as none", () => {
    expect(hostValues(grant)).toEqual(["clipboard.write"]);
    expect(hostValues({ ...grant, host: undefined } as unknown as PluginPermissions)).toEqual([]);
  });
});

describe("revokeErrorText", () => {
  const fail = (code: number, data?: unknown) => new RpcFailure({ code, message: "server words", data });
  it("tells a changed grant, a busy workspace and a missing one apart", () => {
    expect(revokeErrorText(fail(codes.conflict, { reason: "changed" }), "Git", "Main")).toContain("changed");
    expect(revokeErrorText(fail(codes.busy), "Git", "Main")).toContain("under way");
    expect(revokeErrorText(fail(codes.notFound, { reason: "not-added" }), "Git", "Main")).toBe("Git is not added to Main.");
    expect(revokeErrorText(fail(codes.disconnected), "Git", "Main")).toContain("Not connected");
    expect(revokeErrorText(fail(codes.invalidParams), "Git", "Main")).toContain("server words");
  });
  it("falls back to the message, and handles non-RPC errors", () => {
    expect(revokeErrorText(fail(codes.internal), "Git", "Main")).toBe("server words");
    expect(revokeErrorText(new Error("boom"), "Git", "Main")).toBe("boom");
    expect(revokeErrorText("x", "Git", "Main")).toBe("Something went wrong.");
  });
});
