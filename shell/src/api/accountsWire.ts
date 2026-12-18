// Connected accounts' wire (design: Connected accounts › 7): `accounts.list`, `accounts.connect`,
// `accounts.cancelConnect`, `accounts.signOut`, `accounts.setClient`, `accounts.clearClient` and
// `accounts.grants`, `accounts.revokeGrant`, behind the experimental flag `connectedAccounts` (`-32008` while it is off).
// Every shape is a generated binding; the topic `accounts` carries the same snapshot.

import type { AccountUse } from "@bindings/AccountUse";
import type { AccountsAccountParams } from "@bindings/AccountsAccountParams";
import type { AccountsConnectParams } from "@bindings/AccountsConnectParams";
import type { AccountsConnectResult } from "@bindings/AccountsConnectResult";
import type { AccountsListParams } from "@bindings/AccountsListParams";
import type { AccountsProviderParams } from "@bindings/AccountsProviderParams";
import type { AccountsRevokeGrantParams } from "@bindings/AccountsRevokeGrantParams";
import type { AccountsRevokeGrantResult } from "@bindings/AccountsRevokeGrantResult";
import type { AccountsSetClientParams } from "@bindings/AccountsSetClientParams";
import type { AccountsSignOutParams } from "@bindings/AccountsSignOutParams";
import type { AccountsSignOutResult } from "@bindings/AccountsSignOutResult";
import type { AccountsSnapshot } from "@bindings/AccountsSnapshot";
import type { ProviderView } from "@bindings/ProviderView";

export interface AccountsMethods {
  /** Every provider and account; the topic `accounts` carries the same. */
  "accounts.list": { params: AccountsListParams; result: AccountsSnapshot };
  /** Starts a sign-in (a Reconnect with `account`): the address the shell opens; its end is on the topic. */
  "accounts.connect": { params: AccountsConnectParams; result: AccountsConnectResult };
  /** Ends the provider's sign-in waiting for the browser; none waiting is no error. */
  "accounts.cancelConnect": { params: AccountsProviderParams; result: Record<string, never> };
  /** Forgets the account and its grants in every workspace; `revoke` asks the provider too. */
  "accounts.signOut": { params: AccountsSignOutParams; result: AccountsSignOutResult };
  /** The person's own client; a secret left out keeps the saved one. */
  "accounts.setClient": { params: AccountsSetClientParams; result: ProviderView };
  /** Forgets the person's own client and its secret. */
  "accounts.clearClient": { params: AccountsProviderParams; result: ProviderView };
  /** Which plugins use the account, in which workspaces. */
  "accounts.grants": { params: AccountsAccountParams; result: AccountUse[] };
  /** Takes the account from one plugin in one workspace; `removed` false: it held none there. */
  "accounts.revokeGrant": { params: AccountsRevokeGrantParams; result: AccountsRevokeGrantResult };
}
