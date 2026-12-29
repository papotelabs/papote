// The rules Settings › Connected accounts draws from (design: Connected accounts › 4.6, 7): a
// status's badge, a summary of the scopes in the catalogue's words, the accounts grouped by
// provider, how the last sign-in ended, and an `accounts.*` failure in words. Pure: the calls are
// accounts.ts, the sign-in's state accountConnect.ts.

import type { AccountStatus } from "@bindings/AccountStatus";
import type { AccountUse } from "@bindings/AccountUse";
import type { AccountView } from "@bindings/AccountView";
import type { AccountsRefusal } from "@bindings/AccountsRefusal";
import type { AccountsSnapshot } from "@bindings/AccountsSnapshot";
import type { ProviderView } from "@bindings/ProviderView";
import type { ScopeView } from "@bindings/ScopeView";
import { readNotFound } from "../api/errorData";
import { featureDisabledOf } from "../api/experimentalWire";
import { isRecord } from "../api/json";
import { RpcFailure, codes } from "../api/rpc";
import { acx } from "./accountStrings";
import { listText } from "./catalog";

/* ---------- An account's row ---------- */

/** A badge's look: `ok` connected, `wait` the person must act, `busy` a sign-in runs, `lock` the store is locked. */
export type BadgeTone = "ok" | "wait" | "busy" | "lock";

export interface AccountBadge {
  /** What it says: the status, or `locked` while the store is. */
  state: AccountStatus | "locked";
  tone: BadgeTone;
  text: string;
}

/** The row's badge: a running sign-in first, then a locked store, then the account's status. */
export function accountBadge(status: AccountStatus, storeLocked: boolean): AccountBadge {
  if (status === "connecting") return { state: status, tone: "busy", text: acx("status.connecting") };
  if (storeLocked) return { state: "locked", tone: "lock", text: acx("status.locked") };
  const tone: BadgeTone = status === "ready" || status === "expiresSoon" ? "ok" : "wait";
  return { state: status, tone, text: acx(`status.${status}`) };
}

/** Whether Reconnect is what the row asks of the person: its sign-in ended, or it lacks a scope asked. */
export function asksReconnect(status: AccountStatus): boolean {
  return status === "needsSignIn" || status === "missingScopes";
}

/** `text` with its first letter in upper case: the catalogue writes "read your email" for a card's line. */
function capital(text: string): string {
  return text === "" ? text : text.charAt(0).toLocaleUpperCase("en") + text.slice(1);
}

/**
 * The scopes as the catalogue words them, each once, in the account's order. A scope the
 * catalogue lacks (the base ones every sign-in asks: `openid`, `email`) is left out.
 */
export function scopeWords(scopes: readonly string[], catalogue: readonly ScopeView[]): string[] {
  const seen = new Set<string>();
  const words: string[] = [];
  for (const scope of scopes) {
    const known = catalogue.find((s) => s.value === scope || s.short === scope);
    if (known === undefined || seen.has(known.short)) continue;
    seen.add(known.short);
    words.push(capital(known.words));
  }
  return words;
}

/** The row's second line: what the account lets plugins do, or that it only says who you are. */
export function scopeSummary(account: AccountView, provider: ProviderView | undefined): string {
  const words = scopeWords(account.scopes, provider?.scopes ?? []);
  return words.length === 0 ? acx("account.scopesNone") : words.join(", ");
}

/** The scopes asked and not given, in words: the catalogue's, else as the provider names them. */
export function missingScopes(wanted: readonly string[], catalogue: readonly ScopeView[]): string {
  return listText(wanted.map((w) => {
    const known = catalogue.find((s) => s.value === w || s.short === w);
    return known === undefined ? w : known.words;
  }));
}

/* ---------- The page ---------- */

export interface ProviderGroup {
  provider: ProviderView;
  accounts: AccountView[];
}

/** One group per provider, in the server's order, its accounts by label; an account of an unknown provider is left out. */
export function groupByProvider(snapshot: AccountsSnapshot): ProviderGroup[] {
  return snapshot.providers.map((provider) => ({
    provider,
    accounts: snapshot.accounts.filter((a) => a.provider === provider.id).sort((a, b) => a.label.localeCompare(b.label, "en")),
  }));
}

/**
 * How the provider's last sign-in ended, when there is something to say: why it was not saved, or
 * the scopes the provider did not grant, then the server's doubt when it was saved but may not
 * survive a power cut (`words` with `connected`: connected all the same, so not said as a failure).
 * Null while one runs, when none ended, or when it was saved in full and sure.
 */
export function lastConnectNote(provider: ProviderView): string | null {
  const end = provider.lastConnect;
  if (provider.connecting || end === null) return null;
  if (!end.connected) {
    const words = end.words ?? end.refusal ?? "";
    return words === "" ? null : acx("end.failed", { words });
  }
  const missing = end.missingScopes.length === 0
    ? null
    : acx("end.missing", { provider: provider.name, scopes: missingScopes(end.missingScopes, provider.scopes) });
  const doubt = end.words ?? "";
  if (doubt === "") return missing;
  return missing === null ? `${acx("status.ready")}: ${doubt}` : `${missing} ${capital(doubt)}`;
}

/* ---------- Errors ---------- */

const REFUSALS: readonly AccountsRefusal[] = ["locked", "failed", "wrongAccount", "needsOwnClient"];

/** The refusal a `-32002` from `accounts.*` carries (`AccountsRefusalData`), or null for any other failure. */
export function accountsRefusalOf(error: unknown): AccountsRefusal | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.conflict || !isRecord(error.data)) return null;
  const reason = error.data.reason;
  return REFUSALS.find((r) => r === reason) ?? null;
}

/**
 * An `accounts.*` failure in words, for `providerName`'s group or one of its rows: the feature
 * turned off, a provider that needs the person's own client, a locked store, an account gone;
 * else what the server said (a failed sign-in's words are for the person).
 */
export function accountsErrorText(error: unknown, providerName: string, messageOf: (error: unknown) => string): string {
  if (featureDisabledOf(error) === "connectedAccounts") return acx("error.off");
  switch (accountsRefusalOf(error)) {
    case "needsOwnClient": return acx("error.needsOwnClient", { provider: providerName });
    case "locked": return acx("error.locked");
    default: break;
  }
  if (error instanceof RpcFailure && error.code === codes.notFound && readNotFound(error.data) === "unknown-account") return acx("error.unknownAccount");
  return messageOf(error);
}

/** A failed Revoke in words: `-32602` names a workspace removed since; else as {@link accountsErrorText}. */
export function revokeErrorText(error: unknown, providerName: string, messageOf: (error: unknown) => string): string {
  if (error instanceof RpcFailure && error.code === codes.invalidParams) return acx("error.unknownWorkspace");
  return accountsErrorText(error, providerName, messageOf);
}

/* ---------- Used by ---------- */

/** A Used by entry in words: the plugin's and the workspace's names, as the snapshot gave them. */
export function useWords(use: AccountUse): string {
  return acx("account.use", { plugin: use.pluginName, workspace: use.workspaceName });
}
