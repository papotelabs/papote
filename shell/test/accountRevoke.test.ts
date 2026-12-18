// Revoke on a Used by entry (design: Connected accounts › 4.6): the call takes the account, plugin
// and workspace by id; the entry is busy while it is asked and a second press does nothing;
// `removed: false` says nothing (the topic follows); a failure is said, and cleared by the next press.

import type { AccountUse } from "@bindings/AccountUse";
import type { AccountsRevokeGrantParams } from "@bindings/AccountsRevokeGrantParams";
import type { AccountsRevokeGrantResult } from "@bindings/AccountsRevokeGrantResult";
import { describe, expect, it } from "vitest";
import { createRevokeFlow, useKey } from "../src/state/accountRevoke";

const mail: AccountUse = { workspace: "dev", workspaceName: "Development", plugin: "mail", pluginName: "Mail", scopes: [] };
const cal: AccountUse = { workspace: "dev", workspaceName: "Development", plugin: "cal", pluginName: "Calendar", scopes: [] };

/** A revoke the test answers by hand. */
function held() {
  const calls: AccountsRevokeGrantParams[] = [];
  const answers: { ok: (r: AccountsRevokeGrantResult) => void; fail: (e: unknown) => void }[] = [];
  const revoke = (params: AccountsRevokeGrantParams) =>
    new Promise<AccountsRevokeGrantResult>((ok, fail) => {
      calls.push(params);
      answers.push({ ok, fail });
    });
  return { calls, answers, revoke };
}

describe("Revoke", () => {
  it("asks by ids, keeps the entry busy until answered, and ignores a second press", async () => {
    const h = held();
    const flow = createRevokeFlow(() => "acc_1", { revoke: h.revoke, failed: () => "x" });
    const first = flow.revoke(mail);
    expect(flow.busy(mail)).toBe(true);
    expect(flow.busy(cal)).toBe(false);
    void flow.revoke(mail);
    expect(h.calls).toEqual([{ account: "acc_1", plugin: "mail", workspace: "dev" }]);
    h.answers[0]?.ok({ removed: true });
    await first;
    expect(flow.busy(mail)).toBe(false);
    expect(flow.error()).toBeNull();
  });

  it("says nothing when the grant was already gone", async () => {
    const flow = createRevokeFlow(() => "acc_1", { revoke: () => Promise.resolve({ removed: false }), failed: () => "x" });
    await flow.revoke(mail);
    expect(flow.error()).toBeNull();
    expect(flow.busy(mail)).toBe(false);
  });

  it("says a failure in words, and clears it at the next press", async () => {
    let fail = true;
    const seen: unknown[] = [];
    const flow = createRevokeFlow(() => "acc_1", {
      revoke: () => (fail ? Promise.reject(new Error("gone")) : Promise.resolve({ removed: true })),
      failed: (e) => {
        seen.push(e);
        return "That workspace no longer exists.";
      },
    });
    await flow.revoke(cal);
    expect(flow.error()).toBe("That workspace no longer exists.");
    expect(seen).toHaveLength(1);
    expect(flow.busy(cal)).toBe(false);
    fail = false;
    await flow.revoke(cal);
    expect(flow.error()).toBeNull();
  });

  it("keys an entry by workspace and plugin", () => {
    expect(useKey(mail)).toBe("dev/mail");
  });
});
