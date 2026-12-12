// The add-plugin card of a plugin not installed yet: its own source plan (apart from the install
// view's), the answer once installed (at once with the plan when it asks nothing new, else the Add
// dialog asks), and the words of an answer only such a card can meet.

import type { AddPlan } from "@bindings/AddPlan";
import type { CardAnswer } from "@bindings/CardAnswer";
import type { PlannedPlugin } from "@bindings/PlannedPlugin";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import { beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const answers: (() => Promise<unknown>)[] = [];
  const plans: (() => Promise<unknown>)[] = [];
  return {
    calls,
    answers,
    plans,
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
  addPlugin: () => Promise.reject(new Error("a card never adds by itself")),
}));

const { RpcFailure, codes } = await import("../src/api/rpc");
const { createSourceInstall, forgetSourceInstall, prepareSourceInstall, sourceInstallState } = await import("../src/state/sourceInstall");
const { addWithPlan, answerAfterInstall, installAnswerErrorText } = await import("../src/state/addPluginInstall");

function perms(over: Partial<PluginPermissions> = {}): PluginPermissions {
  return { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [], ...over };
}
function planned(id: string, permissions: PluginPermissions): PlannedPlugin {
  return { id, name: id, version: "1.0.0", description: "", permissions, unusableHere: [], programFlags: [], hostFlags: [], backend: null, programChecks: [], power: false };
}
const addPlan = (...plugins: PlannedPlugin[]): AddPlan => ({ plugins });
const result = { planId: "p1" } as unknown as PluginSourcePlanResult;
const github = { source: "papote", plugin: "github" };
const failure = (code: number) => new RpcFailure({ code, message: "refused" });

beforeEach(() => {
  fake.calls.length = 0;
  fake.answers.length = 0;
  fake.plans.length = 0;
  forgetSourceInstall();
});

describe("a card's own source plan", () => {
  it("downloads apart from the install view's, and forgetting one leaves the other", async () => {
    const card = createSourceInstall();
    fake.answers.push(() => Promise.resolve(result));
    await card.prepare(github);
    expect(card.state()).toEqual({ status: "ready", from: github, result });
    expect(sourceInstallState()).toEqual({ status: "idle" });

    fake.answers.push(() => Promise.resolve(result));
    await prepareSourceInstall({ source: "acme", plugin: "jira" });
    forgetSourceInstall();
    expect(card.state()).toEqual({ status: "ready", from: github, result });
    card.expire();
    expect(card.state()).toMatchObject({ status: "refused", refusal: { reason: "plan-expired" } });
    card.forget();
    expect(card.state()).toEqual({ status: "idle" });
  });
});

describe("answering once installed", () => {
  const shown = perms({ network: ["api.github.com"] });

  it("answers Add with the plan at once when it asks exactly what the confirmation showed", async () => {
    const plan = addPlan(planned("github", shown));
    fake.plans.push(() => Promise.resolve(plan));
    const sent: CardAnswer[] = [];
    expect(await answerAfterInstall("dev", "github", shown, (a) => { sent.push(a); return Promise.resolve(); })).toBe("answered");
    expect(sent).toEqual([{ kind: "add-plugin", choice: "add", plan }]);
    expect(addWithPlan(plan)).toEqual({ kind: "add-plugin", choice: "add", plan });
  });

  it("leaves it to the Add dialog when the plan asks more, cannot be read, or nothing was shown", async () => {
    const sent: CardAnswer[] = [];
    const send = (a: CardAnswer) => { sent.push(a); return Promise.resolve(); };
    fake.plans.push(() => Promise.resolve(addPlan(planned("secrets", perms()), planned("github", shown))));
    expect(await answerAfterInstall("dev", "github", shown, send)).toBe("ask");
    fake.plans.push(() => Promise.resolve(addPlan(planned("github", perms({ network: ["api.github.com", "github.com"] })))));
    expect(await answerAfterInstall("dev", "github", shown, send)).toBe("ask");
    fake.plans.push(() => Promise.reject(new Error("offline")));
    expect(await answerAfterInstall("dev", "github", shown, send)).toBe("ask");
    // Installed elsewhere since the card was proposed: no confirmation here showed anything.
    expect(await answerAfterInstall("dev", "github", null, send)).toBe("ask");
    expect(fake.plans).toHaveLength(0);
    expect(sent).toEqual([]);
  });
});

describe("an install card's refused answer", () => {
  it("says -32602 is the shell's bug, and leaves busy and the rest to the card's usual words", () => {
    expect(installAnswerErrorText(failure(codes.invalidParams), "GitHub")).toMatch(/without GitHub installed .* bug of the shell.* stays open/);
    expect(installAnswerErrorText(failure(codes.busy), "GitHub")).toBeNull();
    expect(installAnswerErrorText(failure(codes.conflict), "GitHub")).toBeNull();
    expect(installAnswerErrorText(new Error("socket closed"), "GitHub")).toBeNull();
  });
});
