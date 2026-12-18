// Fixtures for the Connected accounts tests: a provider, an account and a plugin's use of it, each
// with every field and one override at a time.

import type { AccountUse } from "@bindings/AccountUse";
import type { AccountView } from "@bindings/AccountView";
import type { ProviderView } from "@bindings/ProviderView";

export function provider(over: Partial<ProviderView> = {}): ProviderView {
  return {
    id: "google",
    name: "Google",
    ownClient: false,
    clientId: null,
    clientSecretSet: false,
    needsClientSecret: false,
    needsOwnClient: false,
    words: null,
    connecting: false,
    lastConnect: null,
    scopes: [
      { short: "gmail.readonly", value: "https://mail/readonly", words: "read your email", size: "medium" },
      { short: "calendar", value: "https://cal", words: "see your calendar", size: "small" },
    ],
    ...over,
  };
}

export function use(over: Partial<AccountUse> = {}): AccountUse {
  return { workspace: "dev", workspaceName: "Dev", plugin: "mail", pluginName: "Mail", scopes: ["gmail.readonly"], ...over };
}

export function account(over: Partial<AccountView> = {}): AccountView {
  return {
    id: "acc_1",
    provider: "google",
    key: "sub-1",
    label: "ana@example.com",
    scopes: ["gmail.readonly"],
    scopesWanted: [],
    status: "ready",
    words: null,
    expiresAt: null,
    connectedAt: 1_767_225_600,
    refreshedAt: null,
    ownClient: false,
    usedBy: [],
    ...over,
  };
}
