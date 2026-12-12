// The permission-refused card's words and the add card's sandbox lines.

import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { refusedErrorText, refusedLargeOf, refusedOutcomeOf } from "../src/state/refused";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import { HOME_WORDS, LARGE_WORDS, backendOf, flagFor, homesFor, programFlagsOf, programNameOf } from "../src/state/sandboxLines";

const failure = (code: number) => new RpcFailure({ code, message: "server words" });
const usual = (err: unknown) => (err instanceof Error ? `usual: ${err.message}` : "usual");

describe("refusedOutcomeOf", () => {
  it("reads the three choices and the reload state", () => {
    expect(refusedOutcomeOf({ choice: "allowed-once" })).toEqual({ choice: "allowed-once" });
    expect(refusedOutcomeOf({ choice: "allowed-always", reload: "pending" })).toEqual({ choice: "allowed-always", reload: "pending" });
    expect(refusedOutcomeOf({ choice: "allowed-always", reload: "done" })).toEqual({ choice: "allowed-always", reload: "done" });
    expect(refusedOutcomeOf({ choice: "refused" })).toEqual({ choice: "refused" });
  });

  it("is null for no outcome or another kind's", () => {
    expect(refusedOutcomeOf(null)).toBeNull();
    expect(refusedOutcomeOf({ choice: "continued-once" })).toBeNull();
    expect(refusedOutcomeOf({ decision: "added", reason: null, alsoAdded: [] })).toBeNull();
  });
});

describe("refusedErrorText", () => {
  it("names the button for the card's own failures", () => {
    expect(refusedErrorText(failure(codes.invalidParams), "allow-once", true, usual)).toMatch(/not offered for a file/);
    // Another -32602 (a malformed card id) on a network card: the server's words.
    expect(refusedErrorText(failure(codes.invalidParams), "allow-once", false, usual)).toBe("usual: server words");
    expect(refusedErrorText(failure(codes.conflict), "allow-once", false, usual)).toMatch(/turn has ended/);
    expect(refusedErrorText(failure(codes.conflict), "reload", true, usual)).toMatch(/Nothing is waiting for a reload/);
    expect(refusedErrorText(failure(codes.conflict), "always-allow", false, usual)).toBe("This card was already answered.");
    expect(refusedErrorText(failure(codes.busy), "keep-refused", false, usual)).toMatch(/already being answered/);
  });

  it("leaves anything else to the usual words", () => {
    expect(refusedErrorText(failure(codes.invalidParams), "always-allow", true, usual)).toBe("usual: server words");
    expect(refusedErrorText(failure(codes.disconnected), "allow-once", false, usual)).toBe("usual: server words");
    expect(refusedErrorText(new Error("boom"), "reload", true, usual)).toBe("usual: boom");
  });
});

describe("sandbox lines", () => {
  it("reads programFlags defensively: absent, malformed or with an unknown class", () => {
    expect(programFlagsOf(undefined)).toEqual([]);
    expect(programFlagsOf(null)).toEqual([]);
    expect(programFlagsOf("git")).toEqual([]);
    expect(
      programFlagsOf([
        { name: "git", large: null },
        { name: "docker", large: "machine-control" },
        { name: "x", large: "cosmic" },
        { large: "any-code" },
        3,
      ]),
    ).toEqual([
      { name: "git", large: null },
      { name: "docker", large: "machine-control" },
      { name: "x", large: null },
    ]);
  });

  it("reads the backend kind, null otherwise", () => {
    expect(backendOf("wasm")).toBe("wasm");
    expect(backendOf("native")).toBe("native");
    expect(backendOf(undefined)).toBeNull();
    expect(backendOf("docker")).toBeNull();
  });

  it("matches a programs entry to its flag by the name without version", () => {
    expect(programNameOf("git>=2.40")).toBe("git");
    expect(programNameOf("node")).toBe("node");
    const flags = [
      { name: "git", large: null },
      { name: "bash", large: "any-code" as const },
    ];
    expect(flagFor(flags, "git>=2.40")).toEqual({ name: "git", large: null });
    expect(flagFor(flags, "bash")?.large).toBe("any-code");
    expect(flagFor(flags, "cargo")).toBeNull();
    expect(flagFor([], "git")).toBeNull();
  });

  it("words every large class as the wiki's table", () => {
    expect(LARGE_WORDS).toEqual({
      "machine-control": "full control of the machine",
      "any-code": "can run any code",
      "remote-access": "remote access",
      elevation: "elevation",
    });
  });

  it("reads a program's tool homes from the permissions, defensively", () => {
    const permissions = (homes: unknown) =>
      ({
        files: { read: [], write: [], cache: [] },
        programs: { always: ["cargo>=1.80", "git"], detect: [], homes },
        network: [],
        embed: [],
        secrets: [],
        host: [],
      }) as unknown as PluginPermissions;
    const p = permissions({ cargo: ["RUSTUP_HOME", "CARGO_HOME", "HOME"], git: "CARGO_HOME" });
    expect(homesFor(p, "cargo>=1.80")).toEqual(["RUSTUP_HOME", "CARGO_HOME"]);
    expect(homesFor(p, "git")).toEqual([]);
    expect(homesFor(permissions(undefined), "cargo")).toEqual([]);
    expect(homesFor(permissions(["cargo"]), "cargo")).toEqual([]);
    expect(HOME_WORDS.RUSTUP_HOME).toContain("~/.rustup");
    expect(HOME_WORDS.CARGO_HOME).toContain("~/.cargo");
  });
});

describe("refusedLargeOf", () => {
  it("gives a refused program its large class, for a plugin and for Papote alike", () => {
    expect(refusedLargeOf({ resource: "program", large: "any-code" })).toBe("any-code");
    expect(LARGE_WORDS[refusedLargeOf({ resource: "program", large: "any-code" }) ?? "elevation"]).toBe("can run any code");
    expect(refusedLargeOf({ resource: "program", large: "elevation" })).toBe("elevation");
  });

  it("gives none to an ordinary program, another resource, an older card or an unknown class", () => {
    expect(refusedLargeOf({ resource: "program" })).toBeNull();
    expect(refusedLargeOf({ resource: "network", large: "any-code" })).toBeNull();
    expect(refusedLargeOf({ resource: "program", large: "bogus" })).toBeNull();
    expect(refusedLargeOf({ resource: "program", large: null })).toBeNull();
  });
});
