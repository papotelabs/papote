// Connected accounts' wire as views use it (design: Connected accounts › 7): the topic `accounts`
// (every provider and account, never a token) and the `accounts.*` calls. The rules the page draws
// from are accountRules.ts; the sign-in's own state is accountConnect.ts. A client secret the
// person types passes through here to the request only: it is read from its field when Save is
// pressed and kept nowhere.

import type { AccountsRevokeGrantParams } from "@bindings/AccountsRevokeGrantParams";
import type { AccountsRevokeGrantResult } from "@bindings/AccountsRevokeGrantResult";
import type { AccountsSignOutResult } from "@bindings/AccountsSignOutResult";
import type { AccountsSnapshot } from "@bindings/AccountsSnapshot";
import type { ProviderView } from "@bindings/ProviderView";
import type { Accessor } from "solid-js";
import type { TopicState } from "../api/topics";
import { connection, useTopic } from "./client";

/** The topic `accounts` while the calling component lives; `active` false holds none. */
export function useAccounts(active: Accessor<boolean> = () => true): Accessor<TopicState<AccountsSnapshot>> {
  return useTopic<AccountsSnapshot>(() => (active() ? "accounts" : null));
}

/** Starts a sign-in at `provider` (a Reconnect of `account`): the address to open in the browser. */
export function connectAccount(provider: string, account: string | null): Promise<{ address: string }> {
  return connection.request("accounts.connect", account === null ? { provider } : { provider, account });
}

/** Ends the provider's sign-in waiting for the browser. */
export async function cancelConnect(provider: string): Promise<void> {
  await connection.request("accounts.cancelConnect", { provider });
}

/** Forgets the account, and its grants in every workspace; `revoke` asks the provider too. */
export function signOutAccount(account: string, revoke: boolean): Promise<AccountsSignOutResult> {
  return connection.request("accounts.signOut", { account, revoke });
}

/** Takes the account from one plugin in one workspace (Used by's Revoke); the topic follows. */
export function revokeGrant(params: AccountsRevokeGrantParams): Promise<AccountsRevokeGrantResult> {
  return connection.request("accounts.revokeGrant", params);
}

/** Saves the person's own client; `secret` null keeps the one saved. */
export function setClient(provider: string, clientId: string, secret: string | null): Promise<ProviderView> {
  return connection.request("accounts.setClient", secret === null ? { provider, clientId } : { provider, clientId, clientSecret: secret });
}

/** Forgets the person's own client and its secret. */
export function clearClient(provider: string): Promise<ProviderView> {
  return connection.request("accounts.clearClient", { provider });
}
