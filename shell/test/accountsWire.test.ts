// The `accounts.*` calls of state/accounts.ts: each sends its method with only the params it has
// (no `account` for a first sign-in, no `clientSecret` to keep the saved one), and the topic is
// held only while the caller is active.

import { beforeEach, describe, expect, it, vi } from "vitest";

const request = vi.hoisted(() => vi.fn());
const useTopic = vi.hoisted(() => vi.fn());

vi.mock("../src/state/client", () => ({ connection: { request }, useTopic }));

import { cancelConnect, clearClient, connectAccount, revokeGrant, setClient, signOutAccount, useAccounts } from "../src/state/accounts";

beforeEach(() => {
  request.mockReset();
  useTopic.mockReset();
  request.mockResolvedValue({ ok: true });
});

describe("the accounts calls", () => {
  it("starts a first sign-in without an account, and a reconnect with it", async () => {
    await connectAccount("google", null);
    await connectAccount("google", "acc_1");
    expect(request).toHaveBeenNthCalledWith(1, "accounts.connect", { provider: "google" });
    expect(request).toHaveBeenNthCalledWith(2, "accounts.connect", { provider: "google", account: "acc_1" });
  });

  it("cancels a sign-in by provider and answers nothing", async () => {
    await expect(cancelConnect("google")).resolves.toBeUndefined();
    expect(request).toHaveBeenCalledWith("accounts.cancelConnect", { provider: "google" });
  });

  it("signs out with or without asking the provider to revoke", async () => {
    await signOutAccount("acc_1", true);
    await signOutAccount("acc_1", false);
    expect(request).toHaveBeenNthCalledWith(1, "accounts.signOut", { account: "acc_1", revoke: true });
    expect(request).toHaveBeenNthCalledWith(2, "accounts.signOut", { account: "acc_1", revoke: false });
  });

  it("revokes a grant with the params it is given", async () => {
    const params = { account: "acc_1", workspace: "dev", plugin: "mail" };
    await revokeGrant(params as never);
    expect(request).toHaveBeenCalledWith("accounts.revokeGrant", params);
  });

  it("saves a client with its secret only when one is typed", async () => {
    await setClient("google", "id-1", null);
    await setClient("google", "id-1", "typed");
    expect(request).toHaveBeenNthCalledWith(1, "accounts.setClient", { provider: "google", clientId: "id-1" });
    expect(request).toHaveBeenNthCalledWith(2, "accounts.setClient", { provider: "google", clientId: "id-1", clientSecret: "typed" });
  });

  it("clears a client by provider", async () => {
    await clearClient("google");
    expect(request).toHaveBeenCalledWith("accounts.clearClient", { provider: "google" });
  });

  it("passes the failure of the socket on", async () => {
    request.mockRejectedValue(new Error("refused"));
    await expect(clearClient("google")).rejects.toThrow("refused");
  });
});

describe("useAccounts", () => {
  it("asks the topic while active and none otherwise", () => {
    useTopic.mockReturnValue(() => ({}));
    useAccounts();
    useAccounts(() => false);
    const [active, inactive] = useTopic.mock.calls.map((call) => call[0] as () => string | null);
    expect(active?.()).toBe("accounts");
    expect(inactive?.()).toBeNull();
  });
});
