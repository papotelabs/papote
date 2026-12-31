// Installing from a saved source (row 203 step 8): the source refusals read off the wire and said
// in words, the plan's state (downloading, ready, refused; an older answer never over a newer one;
// expiry), whether Install and add may add at once (D6), and the words the view and the
// confirmation cut around a badge, a fingerprint or a list.

import type { AddPlan } from "@bindings/AddPlan";
import type { PlannedPlugin } from "@bindings/PlannedPlugin";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import { beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const answers: (() => Promise<unknown>)[] = [];
  const adds: { workspace: string; plugin: string; plan: unknown }[] = [];
  const plans: (() => Promise<unknown>)[] = [];
  return {
    calls,
    answers,
    adds,
    plans,
    addFails: { error: null as Error | null },
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        const next = answers.shift();
        return next ? next() : Promise.reject(new Error(`no answer for ${method}`));
      },
    },
  };
});

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
vi.mock("../src/state/plugins", () => ({
  planAdd: () => {
    const next = fake.plans.shift();
    return next ? next() : Promise.reject(new Error("no plan"));
  },
  addPlugin: (workspace: string, plugin: string, plan: unknown) => {
    fake.adds.push({ workspace, plugin, plan });
    return fake.addFails.error ? Promise.reject(fake.addFails.error) : Promise.resolve([plugin]);
  },
}));

const { readInstallRefusal, installRefusalOf } = await import("../src/api/installErrorData");
const { RpcFailure, codes } = await import("../src/api/rpc");
const { refusalText } = await import("../src/state/installStrings");
const { expireSourceInstall, forgetSourceInstall, isFor, isSourceProblem, prepareSourceInstall, refusedState, shouldAskAgain, sourceInstallState } = await import(
  "../src/state/sourceInstall"
);
const { addAfterInstall, addAsksNothingNew, samePermissions } = await import("../src/state/installAdd");
const { fingerprintEnds, ordinal, replacedLine, sourceRefusalWords, six, sixAround } = await import("../src/state/sourceInstallStrings");
const { elidedFingerprint } = await import("../src/state/sourceEdit");

const flush = () => new Promise((r) => setTimeout(r, 0));
const conflict = (data: unknown) => new RpcFailure({ code: codes.conflict, message: "refused", data });

function perms(over: Partial<PluginPermissions> = {}): PluginPermissions {
  return { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [], ...over };
}
function planned(id: string, permissions: PluginPermissions, over: Partial<PlannedPlugin> = {}): PlannedPlugin {
  return { id, name: id, version: "1.0.0", description: "", permissions, unusableHere: [], programFlags: [], hostFlags: [], backend: null, programChecks: [], power: false, ...over };
}
const addPlan = (...plugins: PlannedPlugin[]): AddPlan => ({ plugins });
const result = { planId: "p1" } as unknown as PluginSourcePlanResult;
const github = { source: "papote", plugin: "github" };

beforeEach(() => {
  fake.calls.length = 0;
  fake.answers.length = 0;
  fake.adds.length = 0;
  fake.plans.length = 0;
  fake.addFails.error = null;
  forgetSourceInstall();
});

describe("source refusals off the wire", () => {
  it("reads each source reason in full, and nothing partial", () => {
    expect(readInstallRefusal({ reason: "source-off", source: "acme" })).toEqual({ reason: "source-off", source: "acme" });
    expect(readInstallRefusal({ reason: "source-not-configured", source: "papote" })).toEqual({ reason: "source-not-configured", source: "papote" });
    expect(readInstallRefusal({ reason: "source-unreachable", source: "acme", message: "timed out" })).toEqual({ reason: "source-unreachable", source: "acme", message: "timed out" });
    expect(readInstallRefusal({ reason: "source-expired", source: "acme", message: "timestamp" })).toEqual({ reason: "source-expired", source: "acme", message: "timestamp" });
    expect(readInstallRefusal({ reason: "source-untrusted", source: "acme", message: "hash" })).toEqual({ reason: "source-untrusted", source: "acme", message: "hash" });
    expect(readInstallRefusal({ reason: "not-offered", source: "acme", plugin: "jira", version: null })).toEqual({ reason: "not-offered", source: "acme", plugin: "jira", version: null });
    expect(readInstallRefusal({ reason: "not-offered", source: "acme", plugin: "jira", version: "2.0.0" })).toEqual({ reason: "not-offered", source: "acme", plugin: "jira", version: "2.0.0" });
    expect(readInstallRefusal({ reason: "yanked", source: "acme", plugin: "jira", version: "2.0.0" })).toEqual({ reason: "yanked", source: "acme", plugin: "jira", version: "2.0.0" });
    expect(readInstallRefusal({ reason: "package-mismatch", expected: "jira 2.0.0", found: "jira 1.9.0" })).toEqual({ reason: "package-mismatch", expected: "jira 2.0.0", found: "jira 1.9.0" });
    expect(readInstallRefusal({ reason: "source-unreachable", source: "acme" })).toBeNull();
    expect(readInstallRefusal({ reason: "source-off" })).toBeNull();
    expect(readInstallRefusal({ reason: "yanked", source: "acme", plugin: "jira" })).toBeNull();
    expect(readInstallRefusal({ reason: "package-mismatch", expected: "jira 2.0.0" })).toBeNull();
  });

  it("says each one, naming the source by its name", () => {
    const ctx = { picked: null, nameOf: (id: string) => id, workspaceName: (s: string) => s, sourceName: (id: string) => (id === "acme" ? "Acme internal" : id) };
    expect(refusalText({ reason: "source-unreachable", source: "acme", message: "timed out" }, ctx)).toBe("The source Acme internal could not be reached: timed out");
    expect(refusalText({ reason: "yanked", source: "acme", plugin: "jira", version: "2.0.0" }, ctx)).toBe("jira 2.0.0 was withdrawn by Acme internal and cannot be installed.");
    expect(refusalText({ reason: "not-offered", source: "acme", plugin: "jira", version: null }, ctx)).toBe("Acme internal does not offer jira.");
  });

  it("tells a source's own problem from the package's", () => {
    expect(isSourceProblem({ reason: "source-unreachable", source: "acme", message: "x" })).toBe(true);
    expect(isSourceProblem({ reason: "source-off", source: "acme" })).toBe(true);
    expect(isSourceProblem({ reason: "yanked", source: "acme", plugin: "jira", version: "1" })).toBe(false);
    expect(isSourceProblem({ reason: "plan-expired" })).toBe(false);
    expect(isSourceProblem(null)).toBe(false);
  });
});

describe("the source plan's state", () => {
  it("downloads, then shows the plan", async () => {
    fake.answers.push(() => Promise.resolve(result));
    const done = prepareSourceInstall(github);
    expect(sourceInstallState()).toEqual({ status: "downloading", from: github });
    await done;
    expect(fake.calls).toEqual([{ method: "plugin.sourcePlan", params: { source: "papote", plugin: "github" } }]);
    expect(sourceInstallState()).toEqual({ status: "ready", from: github, result });
  });

  it("keeps why it was refused, and an unknown source apart", async () => {
    fake.answers.push(() => Promise.reject(conflict({ reason: "source-unreachable", source: "papote", message: "timed out" })));
    await prepareSourceInstall(github);
    expect(sourceInstallState()).toMatchObject({ status: "refused", refusal: { reason: "source-unreachable" }, unknownSource: false });
    expect(refusedState(github, conflict({ reason: "unknown-source", id: "gone" }))).toMatchObject({ status: "refused", refusal: null, unknownSource: true });
    expect(refusedState(github, new Error("socket closed"))).toMatchObject({ refusal: null, unknownSource: false, message: "socket closed" });
  });

  it("never lets an older answer replace a newer ask", async () => {
    let first: (v: unknown) => void = () => undefined;
    fake.answers.push(() => new Promise((r) => { first = r; }));
    fake.answers.push(() => Promise.resolve(result));
    const jira = { source: "acme", plugin: "jira" };
    void prepareSourceInstall(github);
    await prepareSourceInstall(jira);
    first({ planId: "old" });
    await flush();
    expect(sourceInstallState()).toEqual({ status: "ready", from: jira, result });
    expect(isFor(sourceInstallState(), jira)).toBe(true);
    expect(isFor(sourceInstallState(), github)).toBe(false);
  });

  it("expires a plan shown, and only one", async () => {
    expireSourceInstall();
    expect(sourceInstallState()).toEqual({ status: "idle" });
    fake.answers.push(() => Promise.resolve(result));
    await prepareSourceInstall(github);
    expireSourceInstall();
    expect(sourceInstallState()).toMatchObject({ status: "refused", refusal: { reason: "plan-expired" } });
    expect(installRefusalOf(conflict({ reason: "plan-expired" }))).toEqual({ reason: "plan-expired" });
  });
});

describe("Install and add", () => {
  const shown = perms({ network: ["api.github.com"], programs: { always: ["gh"], detect: [] } });

  it("adds at once only the plugin, asking exactly what was shown", () => {
    expect(addAsksNothingNew(addPlan(planned("github", shown)), "github", shown)).toBe(true);
    expect(addAsksNothingNew(addPlan(planned("github", perms({ network: ["api.github.com"] }))), "github", shown)).toBe(false);
    expect(addAsksNothingNew(addPlan(planned("github", perms({ ...shown, network: ["api.github.com", "github.com"] }))), "github", shown)).toBe(false);
    expect(addAsksNothingNew(addPlan(planned("secrets", perms()), planned("github", shown)), "github", shown)).toBe(false);
    expect(addAsksNothingNew(addPlan(planned("other", shown)), "github", shown)).toBe(false);
    expect(addAsksNothingNew(addPlan(), "github", shown)).toBe(false);
    expect(addAsksNothingNew(addPlan(planned("github", shown, { programFlags: [{} as PlannedPlugin["programFlags"][number]] })), "github", shown)).toBe(false);
  });

  it("compares the tool folders each program is given, whatever their order", () => {
    const homed = (homes: PluginPermissions["programs"]["homes"]) => perms({ programs: { always: ["cargo", "rustup"], detect: [], homes } });
    const both = homed({ cargo: ["CARGO_HOME", "RUSTUP_HOME"], rustup: ["RUSTUP_HOME"] });
    expect(samePermissions(both, homed({ rustup: ["RUSTUP_HOME"], cargo: ["RUSTUP_HOME", "CARGO_HOME"] }))).toBe(true);
    expect(samePermissions(both, homed({ cargo: ["CARGO_HOME"], rustup: ["RUSTUP_HOME"] }))).toBe(false);
    expect(samePermissions(both, homed({ cargo: ["RUSTUP_HOME"], rustup: ["CARGO_HOME", "RUSTUP_HOME"] }))).toBe(false);
    expect(samePermissions(both, homed(undefined))).toBe(false);
    expect(samePermissions(homed(undefined), homed({}))).toBe(true);
    expect(addAsksNothingNew(addPlan(planned("github", both)), "github", homed({ cargo: ["CARGO_HOME"] }))).toBe(false);
  });

  it("adds with the plan read, else hands over to the Add dialog, else says why", async () => {
    const plan = addPlan(planned("github", shown));
    fake.plans.push(() => Promise.resolve(plan));
    expect(await addAfterInstall("dev", "github", shown)).toEqual({ kind: "added" });
    expect(fake.adds).toEqual([{ workspace: "dev", plugin: "github", plan }]);

    fake.plans.push(() => Promise.resolve(addPlan(planned("secrets", perms()), planned("github", shown))));
    expect(await addAfterInstall("dev", "github", shown)).toEqual({ kind: "ask" });
    fake.plans.push(() => Promise.reject(new Error("offline")));
    expect(await addAfterInstall("dev", "github", shown)).toEqual({ kind: "ask" });
    expect(fake.adds).toHaveLength(1);

    fake.plans.push(() => Promise.resolve(plan));
    fake.addFails.error = new Error("conflicts with jira");
    expect(await addAfterInstall("dev", "github", shown)).toEqual({ kind: "failed", message: "conflicts with jira" });
  });
});

describe("the words", () => {
  it("cuts a sentence around the element drawn in it", () => {
    expect(sixAround("confirm.badge", "badge", { source: "Papote catalogue" })).toEqual([
      "Papote installs it with the ",
      " badge; it updates from Papote catalogue only.",
    ]);
    expect(sixAround("confirm.signed", "fingerprint", { source: "Acme" })).toEqual(["Signed by Acme's key (", ")"]);
    expect(six("confirm.installAndAdd", { workspace: "Dev" })).toBe("Install and add to Dev");
  });

  it("shortens a fingerprint and ranks a source", () => {
    expect(fingerprintEnds("4f9a 33c1 d7e0 a1b2 c21e")).toBe("4f9a…c21e");
    expect(fingerprintEnds("4f9a")).toBe("4f9a");
    expect(elidedFingerprint("4f9a 33c1 d7e0 a1b2 0000 c21e", 3)).toBe("4f9a 33c1 d7e0 … c21e");
    expect(elidedFingerprint("4f9a 33c1", 3)).toBe("4f9a 33c1");
    expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 103].map(ordinal)).toEqual(["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "103rd"]);
  });

  it("says what is installed now, and from a file", () => {
    expect(replacedLine(null, null)).toBe("Not installed");
    expect(replacedLine("1.0.3", { kind: "file", path: "D:\\x.zip" })).toBe("1.0.3 installed from a file");
    expect(replacedLine("1.0.3", { kind: "source", id: "acme", keyFingerprint: "x" })).toBe("1.0.3 installed");
  });
});

describe("a refusal in the view", () => {
  const names = (id: string) => (id === "papote" ? "Papote catalogue" : id);

  it("says a source's problem in a short heading, its message under it", () => {
    expect(sourceRefusalWords({ reason: "source-unreachable", source: "papote", message: "Failed to fetch file:///x" }, "GitHub", names, "09:12")).toEqual({
      title: "GitHub cannot be downloaded: Papote catalogue is unreachable since 09:12.",
      detail: "Failed to fetch file:///x",
    });
    expect(sourceRefusalWords({ reason: "source-unreachable", source: "papote", message: "x" }, "GitHub", names, null).title).toBe(
      "GitHub cannot be downloaded: Papote catalogue is unreachable.",
    );
    expect(sourceRefusalWords({ reason: "source-untrusted", source: "papote", message: "hash" }, "GitHub", names, null).detail).toBe("hash");
  });

  it("says the package's refusals and an expired plan in a sentence of their own", () => {
    expect(sourceRefusalWords({ reason: "package-mismatch", expected: "github 1.3.0", found: "github 1.2.0" }, "GitHub", names, null)).toEqual({
      title: "The package is not the one asked for: expected github 1.3.0, but it holds github 1.2.0.",
      detail: null,
    });
    expect(sourceRefusalWords({ reason: "plan-expired" }, "GitHub", names, null).title).toMatch(/^The package downloaded has expired/);
  });
});

describe("asking again after a problem of the source", () => {
  it("asks by itself only when the source turns healthy after a refusal for its problem", () => {
    expect(shouldAskAgain(true, true)).toBe(true);
    // Healthy all along, or a refusal of the package: never in a loop.
    expect(shouldAskAgain(true, false)).toBe(false);
    expect(shouldAskAgain(false, true)).toBe(false);
  });

  it("Retry asks for the plan straight away: plugin.sourcePlan re-checks the source itself (D19)", async () => {
    fake.answers.push(() => Promise.reject(new Error("offline")));
    await prepareSourceInstall(github);
    expect(fake.calls).toEqual([{ method: "plugin.sourcePlan", params: { source: "papote", plugin: "github" } }]);
    expect(sourceInstallState()).toMatchObject({ status: "refused", message: "offline" });
  });
});
