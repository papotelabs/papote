// The custom profile editor's logic (views/custom.ts) and the + menu's order with custom profiles
// (views/model.ts): reading the backend's answers, the fields and back, and the core's limits.

import { describe, expect, it } from "vitest";
import { commandLine, customProfilesOf, draftOf, joinArgs, profileOf, splitArgs, type Draft } from "../views/custom.ts";
import { defaultProfile, menuProfiles, profilesOf } from "../views/model.ts";
import { strings } from "../views/strings.ts";

const draft = (over: Partial<Draft> = {}): Draft => ({ name: "build-box", program: "ssh", args: "marc@build-box.lan", cwd: "", env: [], icon: "server", ...over });
/** The editor's rows from `[name, value]` pairs. */
const rows = (...pairs: [string, string][]) => pairs.map(([name, value]) => ({ name, value }));
const problem = (d: Draft) => {
  const out = profileOf(d, "");
  return "problem" in out ? out.problem : null;
};

describe("arguments", () => {
  it("split at spaces, a quoted part kept whole, and join back to the same list", () => {
    expect(splitArgs("  -p 22   marc@box ")).toEqual(["-p", "22", "marc@box"]);
    expect(splitArgs("--cd \"C:\\My folder\" \"\" x")).toEqual(["--cd", "C:\\My folder", "", "x"]);
    expect(splitArgs("")).toEqual([]);
    const args = ["--cd", "C:\\My folder", "", "plain"];
    expect(joinArgs(args)).toBe("--cd \"C:\\My folder\" \"\" plain");
    expect(splitArgs(joinArgs(args))).toEqual(args);
  });
});

describe("the editor's fields", () => {
  const saved = { id: "custom:box", name: "box", program: "ssh", args: ["-p", "2 2"], cwd: "C:\\work", env: { TERM: "xterm", A: "b=c" }, icon: "server" };

  it("come from a saved profile and go back to the same profile", () => {
    const d = draftOf(saved);
    expect(d).toEqual({ name: "box", program: "ssh", args: "-p \"2 2\"", cwd: "C:\\work", env: rows(["TERM", "xterm"], ["A", "b=c"]), icon: "server" });
    expect(profileOf(d, "custom:box")).toEqual({ profile: saved });
    expect(draftOf(null)).toEqual({ name: "", program: "", args: "", cwd: "", env: [], icon: "terminal" });
  });

  it("a new profile has no id, a blank folder is none, blank env rows are skipped", () => {
    expect(profileOf(draft({ name: "  box ", cwd: "  ", env: rows(["", ""], [" A ", "1"], ["", ""]) }), "")).toEqual({
      profile: { name: "box", program: "ssh", args: ["marc@build-box.lan"], cwd: null, env: { A: "1" }, icon: "server" },
    });
  });

  it("are refused with the core's limits, naming the field", () => {
    expect(problem(draft({ name: " " }))).toMatchObject({ field: "name", key: "bad.name" });
    expect(problem(draft({ name: "n".repeat(61) }))).toMatchObject({ field: "name" });
    expect(problem(draft({ name: "é".repeat(60) }))).toBeNull();
    expect(problem(draft({ program: "" }))).toMatchObject({ field: "program" });
    expect(problem(draft({ args: Array(65).fill("a").join(" ") }))).toMatchObject({ field: "args", key: "bad.args" });
    expect(problem(draft({ args: `a ${"é".repeat(2049)}` }))).toMatchObject({ field: "args", key: "bad.arg", vars: { n: 2 } });
    expect(problem(draft({ env: rows(["A", "1"], ["", "no name"]) }))).toMatchObject({ field: "env", key: "bad.envLine", vars: { n: 2 } });
    expect(problem(draft({ env: rows(["1A", "x"]) }))).toMatchObject({ key: "bad.envName" });
    expect(problem(draft({ env: rows(["papote_token", "x"]) }))).toMatchObject({ key: "bad.envPapote" });
    expect(problem(draft({ env: rows(["A", "1"], ["A", "2"]) }))).toMatchObject({ key: "bad.envTwice" });
    expect(problem(draft({ env: rows(["A", "v".repeat(32 * 1024 + 1)]) }))).toMatchObject({ key: "bad.envValue" });
    expect(problem(draft({ env: Array.from({ length: 65 }, (_, i) => ({ name: `V${String(i)}`, value: "x" })) }))).toMatchObject({ key: "bad.envCount" });
    expect(problem(draft({ env: rows(["A", "x\0y"]) }))).toMatchObject({ field: "env", key: "bad.nul" });
    expect(problem(draft({ icon: "Server" }))).toMatchObject({ field: "icon" });
    expect(problem(draft({ program: "ss\0h" }))).toMatchObject({ key: "bad.nul" });
  });

  it("say their sizes in KB, as Papote writes them", () => {
    const s = strings("en");
    const arg = problem(draft({ args: `a ${"é".repeat(2049)}` }));
    const value = problem(draft({ env: rows(["A", "v".repeat(32 * 1024 + 1)]) }));
    expect(arg && s.t(arg.key, arg.vars)).toBe("Arguments: argument 2 is over 4 KB.");
    expect(value && s.t(value.key, value.vars)).toBe("Row 1: the value is over 32 KB.");
  });
});

describe("reading the backend", () => {
  it("keeps the custom profiles, skipping rows that are not one", () => {
    const list = customProfilesOf({ profiles: [
      { id: "custom:a", name: "a", program: "cmd", args: ["/k", 3], cwd: "", env: { A: "1", B: 2 } },
      { id: "pwsh", name: "not custom", program: "x" },
      { id: "custom:b", name: "b" },
    ] });
    expect(list).toEqual([{ id: "custom:a", name: "a", program: "cmd", args: ["/k"], cwd: null, env: { A: "1" }, icon: "terminal" }]);
    expect(customProfilesOf({})).toBeNull();
    expect(commandLine({ id: "custom:a", name: "a", program: "ssh", args: ["marc@box"], cwd: null, env: {}, icon: "server" })).toBe("ssh marc@box");
  });

  it("lists the detected profiles, the default first, then the custom ones, and never makes a custom one the default", () => {
    const profiles = profilesOf({ profiles: [
      { id: "custom:a", name: "a", source: "custom", default: true },
      { id: "cmd", name: "Command Prompt", source: "detected", default: false },
      { id: "pwsh", name: "PowerShell 7", source: "detected", default: true },
    ] }) ?? [];
    expect(profiles.map((p) => [p.id, p.default, p.custom])).toEqual([["custom:a", false, true], ["cmd", false, false], ["pwsh", true, false]]);
    expect(menuProfiles(profiles).map((p) => p.id)).toEqual(["pwsh", "cmd", "custom:a"]);
    const noDefault = profiles.map((p) => ({ ...p, default: false }));
    expect(defaultProfile(noDefault)?.id).toBe("cmd");
    expect(defaultProfile(profiles.filter((p) => p.custom))).toBeNull();
  });
});
