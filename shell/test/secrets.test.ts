// The secret store's rules in the shell: which refusal a failure carries, what a new master
// password must be, the store's state as Settings › Secrets draws it, the held count, the locked
// line's detection, and the `notice` fields of a locked store and a missing program.

import type { SecretStoreStatus } from "@bindings/SecretStoreStatus";
import { describe, expect, it } from "vitest";
import { noticeOf } from "../src/api/incomingWire";
import { RpcFailure, codes } from "../src/api/rpc";
import {
  MIN_PASSWORD,
  heldCount,
  newPasswordMistake,
  refusalText,
  refusedPasswordMistake,
  secretRefOf,
  secretsErrorText,
  secretsRefusalOf,
  storeStateOf,
} from "../src/state/secretRules";

const refusal = (reason: unknown) => new RpcFailure({ code: codes.conflict, message: "refused", data: { reason } });
const status = (over: Partial<SecretStoreStatus>): SecretStoreStatus => ({
  mode: "vault",
  locked: false,
  vaultAvailable: true,
  created: true,
  ...over,
});

describe("secretsRefusalOf", () => {
  it("reads each refusal of a -32002", () => {
    for (const r of ["locked", "wrongPassword", "noPassword", "noVault", "notPasswordMode", "weakPassword", "unreadable", "unavailable"] as const) {
      expect(secretsRefusalOf(refusal(r))).toBe(r);
    }
  });

  it("is null for another code, an unknown reason or no data", () => {
    expect(secretsRefusalOf(new RpcFailure({ code: codes.invalidParams, message: "x", data: { reason: "locked" } }))).toBeNull();
    expect(secretsRefusalOf(refusal("melted"))).toBeNull();
    expect(secretsRefusalOf(new RpcFailure({ code: codes.conflict, message: "x" }))).toBeNull();
    expect(secretsRefusalOf(new Error("x"))).toBeNull();
  });

  it("says a refusal in words, else the fallback", () => {
    expect(secretsErrorText(refusal("weakPassword"), () => "no")).toBe(refusalText("weakPassword"));
    expect(refusalText("weakPassword")).toContain(String(MIN_PASSWORD));
    expect(secretsErrorText(new Error("boom"), (e) => (e as Error).message)).toBe("boom");
  });
});

describe("newPasswordMistake", () => {
  it("wants a password, at least 8 characters, typed twice alike, and names the field at fault", () => {
    expect(newPasswordMistake("", "")).toEqual({ field: "first", text: "Type a password." });
    expect(newPasswordMistake("1234567", "1234567")).toMatchObject({ field: "first" });
    expect(newPasswordMistake("1234567", "1234567")?.text).toContain("8");
    expect(newPasswordMistake("12345678", "12345679")).toEqual({ field: "again", text: "The two passwords differ. Type it again." });
    expect(newPasswordMistake("12345678", "12345678")).toBeNull();
  });

  it("counts characters, not UTF-16 units, and never says the password", () => {
    // Seven emoji are fourteen UTF-16 units: still too short.
    const seven = "🔑".repeat(7);
    const problem = newPasswordMistake(seven, seven);
    expect(problem).not.toBeNull();
    expect(problem?.text).not.toContain("🔑");
    expect(newPasswordMistake("🔑".repeat(8), "🔑".repeat(8))).toBeNull();
  });
});

describe("refusedPasswordMistake", () => {
  it("puts a wrong password at the current one, a weak one at the new one, and is null for a real failure", () => {
    expect(refusedPasswordMistake(refusal("wrongPassword"))).toEqual({ field: "current", text: "This is not the current password. Nothing was changed." });
    expect(refusedPasswordMistake(refusal("weakPassword"))).toMatchObject({ field: "first" });
    expect(refusedPasswordMistake(refusal("unreadable"))).toBeNull();
    expect(refusedPasswordMistake(new Error("socket closed"))).toBeNull();
  });
});

describe("storeStateOf", () => {
  it("reads the mockup's states", () => {
    expect(storeStateOf(status({}))).toBe("vault");
    expect(storeStateOf(status({ mode: "password" }))).toBe("open");
    expect(storeStateOf(status({ mode: "password", vaultAvailable: false }))).toBe("novault-open");
    expect(storeStateOf(status({ mode: "password", locked: true }))).toBe("locked");
  });

  it("says not set up before the file exists, and a problem first", () => {
    // No vault and no file: password, locked, not created (wiki: Secrets › As built).
    expect(storeStateOf(status({ mode: "password", locked: true, vaultAvailable: false, created: false }))).toBe("not-created");
    expect(storeStateOf(status({ problem: "vaultKeyMissing", created: false }))).toBe("problem");
  });
});

describe("heldCount", () => {
  it("counts the secrets set and the plugins that have any", () => {
    expect(heldCount({})).toEqual({ count: 0, plugins: 0 });
    expect(heldCount({ github: ["token", "webhook"], wiki: ["confluence"], empty: [] })).toEqual({ count: 3, plugins: 2 });
  });
});

describe("secretRefOf", () => {
  it("splits a reference", () => {
    expect(secretRefOf("secret:github/token")).toEqual({ plugin: "github", id: "token" });
    expect(secretRefOf("secret:github")).toBeNull();
    expect(secretRefOf("github/token")).toBeNull();
  });
});

describe("noticeOf: the locked store and a missing program", () => {
  it("keeps secretStoreLocked only when true", () => {
    expect(noticeOf({ workspace: "dev", title: "The secret store is locked", secretStoreLocked: true })).toEqual({
      workspace: "dev",
      title: "The secret store is locked",
      secretStoreLocked: true,
    });
    expect(noticeOf({ workspace: "dev", title: "t", secretStoreLocked: "yes" })).toEqual({ workspace: "dev", title: "t" });
  });

  it("keeps a missing program it can read, and drops one it cannot", () => {
    const programMissing = { plugin: "files", program: "rg", reason: "rg is no longer at C:/rg.exe: detect the programs again" };
    expect(noticeOf({ workspace: "dev", title: "files could not run rg: it is missing.", programMissing })).toEqual({
      workspace: "dev",
      title: "files could not run rg: it is missing.",
      programMissing,
    });
    expect(noticeOf({ workspace: "dev", title: "t", programMissing: { plugin: "files" } })).toEqual({ workspace: "dev", title: "t" });
  });
});
