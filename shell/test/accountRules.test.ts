// The rules Settings › Connected accounts draws from (design: Connected accounts › 4.6, 7): the
// status badge (a locked store over the status, a running sign-in over both), the scopes in the
// catalogue's words, the groups by provider, how the last sign-in ended, and a failure in words.
// Also Used by in names and a failed Revoke, and the account card: its details kept in view on a
// plugin's card that grants reach, and its words not called the plugin's own.

import type { AccountView } from "@bindings/AccountView";
import type { ProviderView } from "@bindings/ProviderView";
import type { ScopeView } from "@bindings/ScopeView";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import {
  accountBadge,
  accountsErrorText,
  accountsRefusalOf,
  asksReconnect,
  groupByProvider,
  lastConnectNote,
  missingScopes,
  revokeErrorText,
  scopeSummary,
  scopeWords,
  useWords,
} from "../src/state/accountRules";
import { detailsInView, pluginWhoText } from "../src/state/cardOutcomes";

const SCOPES: ScopeView[] = [
  { short: "gmail.readonly", value: "https://www.googleapis.com/auth/gmail.readonly", words: "read your email", size: "large" },
  { short: "gmail.send", value: "https://www.googleapis.com/auth/gmail.send", words: "send email as you", size: "large" },
];

const provider = (over: Partial<ProviderView> = {}): ProviderView => ({
  id: "google", name: "Google", ownClient: false, clientId: null, clientSecretSet: false, needsClientSecret: true,
  needsOwnClient: false, words: null, connecting: false, lastConnect: null, scopes: SCOPES, ...over,
});

const account = (over: Partial<AccountView> = {}): AccountView => ({
  id: "acc_1", provider: "google", key: "me@gmail.com", label: "me@gmail.com", scopes: [], scopesWanted: [], status: "ready",
  words: null, expiresAt: null, connectedAt: 1, refreshedAt: null, ownClient: true, usedBy: [], ...over,
});

const failure = (code: number, message: string, data?: unknown) => new RpcFailure({ code, message, data });
const messageOf = (e: unknown) => (e instanceof Error ? e.message : String(e));

describe("the status badge", () => {
  it("says each status, a running sign-in first, then a locked store", () => {
    expect(accountBadge("ready", false)).toEqual({ state: "ready", tone: "ok", text: "Connected" });
    expect(accountBadge("expiresSoon", false)).toMatchObject({ tone: "ok", text: "Connected" });
    expect(accountBadge("needsSignIn", false)).toEqual({ state: "needsSignIn", tone: "wait", text: "Sign in again" });
    expect(accountBadge("missingScopes", false)).toMatchObject({ tone: "wait" });
    expect(accountBadge("ready", true)).toEqual({ state: "locked", tone: "lock", text: "Store locked" });
    expect(accountBadge("connecting", true)).toEqual({ state: "connecting", tone: "busy", text: "Connecting" });
  });

  it("makes Reconnect the row's main button when it must sign in again or lacks a scope", () => {
    expect(asksReconnect("needsSignIn")).toBe(true);
    expect(asksReconnect("missingScopes")).toBe(true);
    expect(asksReconnect("ready")).toBe(false);
    expect(asksReconnect("connecting")).toBe(false);
  });
});

describe("the scopes", () => {
  it("words each catalogue scope once, by value or short name, and leaves the base ones out", () => {
    const scopes = ["openid", "email", SCOPES[0]?.value ?? "", "gmail.readonly", "https://www.googleapis.com/auth/gmail.send"];
    expect(scopeWords(scopes, SCOPES)).toEqual(["Read your email", "Send email as you"]);
    expect(scopeSummary(account({ scopes }), provider())).toBe("Read your email, Send email as you");
  });

  it("says an account with base scopes only tells who you are", () => {
    expect(scopeSummary(account({ scopes: ["openid", "email", "profile"] }), provider())).toBe("Your name and email only");
    expect(scopeSummary(account(), undefined)).toBe("Your name and email only");
  });

  it("names the scopes missing in words, else as the provider wrote them", () => {
    expect(missingScopes(["gmail.send", "https://example/other"], SCOPES)).toBe("send email as you and https://example/other");
  });
});

describe("the groups", () => {
  it("keeps the server's provider order, each with its accounts by label", () => {
    const groups = groupByProvider({
      providers: [provider(), provider({ id: "microsoft", name: "Microsoft" }), provider({ id: "meta", name: "Meta" })],
      accounts: [
        account({ id: "b", label: "zoe@gmail.com" }),
        account({ id: "c", provider: "microsoft", label: "me@contoso.com" }),
        account({ id: "a", label: "anna@gmail.com" }),
        account({ id: "x", provider: "github", label: "lost" }),
      ],
    });
    expect(groups.map((g) => [g.provider.id, g.accounts.map((a) => a.id)])).toEqual([["google", ["a", "b"]], ["microsoft", ["c"]], ["meta", []]]);
  });
});

describe("how the last sign-in ended", () => {
  it("says why it was not saved, or what was not granted, and nothing else", () => {
    const end = { connected: false, account: null, missingScopes: [], refusal: "wrongAccount" as const, words: "another account signed in" };
    expect(lastConnectNote(provider({ lastConnect: end }))).toBe("The last sign-in did not finish: another account signed in");
    expect(lastConnectNote(provider({ lastConnect: { ...end, words: null } }))).toBe("The last sign-in did not finish: wrongAccount");
    expect(lastConnectNote(provider({ lastConnect: end, connecting: true }))).toBeNull();
    const partial = { connected: true, account: "acc_1", missingScopes: ["gmail.send"], refusal: null, words: null };
    expect(lastConnectNote(provider({ lastConnect: partial }))).toBe("Connected, but Google did not grant everything asked: send email as you.");
    expect(lastConnectNote(provider({ lastConnect: { ...partial, missingScopes: [] } }))).toBeNull();
    expect(lastConnectNote(provider())).toBeNull();
  });

  it("says a sign-in saved but unsure is connected, then its doubt, never as a failure", () => {
    const doubt = "the change was saved, but it may not survive a power cut";
    const saved = { connected: true, account: "acc_1", missingScopes: [], refusal: null, words: doubt };
    expect(lastConnectNote(provider({ lastConnect: saved }))).toBe(`Connected: ${doubt}`);
    expect(lastConnectNote(provider({ lastConnect: { ...saved, missingScopes: ["gmail.send"] } }))).toBe(
      "Connected, but Google did not grant everything asked: send email as you. The change was saved, but it may not survive a power cut",
    );
    expect(lastConnectNote(provider({ lastConnect: { ...saved, words: "" } }))).toBeNull();
  });
});

describe("a failure in words", () => {
  it("reads the refusal of a -32002, and nothing from another error", () => {
    expect(accountsRefusalOf(failure(codes.conflict, "x", { reason: "needsOwnClient" }))).toBe("needsOwnClient");
    expect(accountsRefusalOf(failure(codes.conflict, "x", { reason: "locked" }))).toBe("locked");
    expect(accountsRefusalOf(failure(codes.conflict, "x", { reason: "teleport" }))).toBeNull();
    expect(accountsRefusalOf(failure(codes.invalidParams, "x", { reason: "locked" }))).toBeNull();
    expect(accountsRefusalOf(new Error("x"))).toBeNull();
  });

  it("says what to do for each refusal, and the server's words otherwise", () => {
    const text = (e: unknown) => accountsErrorText(e, "Meta", messageOf);
    expect(text(failure(codes.conflict, "x", { reason: "needsOwnClient" }))).toBe("Meta needs your own client first: enter it under Advanced.");
    expect(text(failure(codes.conflict, "x", { reason: "locked" }))).toBe("The secret store is locked. Unlock it, then try again.");
    expect(text(failure(codes.notFound, "x", { reason: "unknown-account" }))).toBe("This account is no longer connected.");
    expect(text(failure(codes.featureDisabled, "x", { flag: "connectedAccounts" }))).toBe("Connected accounts were turned off in Experimental.");
    expect(text(failure(codes.conflict, "the token endpoint refused the code", { reason: "failed" }))).toBe("the token endpoint refused the code");
    expect(text(failure(codes.invalidParams, "invalid client id"))).toBe("invalid client id");
  });
});

describe("Used by", () => {
  const use = { workspace: "dev", workspaceName: "Development", plugin: "mail", pluginName: "Mail", scopes: [] };

  it("names the plugin and the workspace by their names, never their ids", () => {
    expect(useWords(use)).toBe("Mail in Development");
  });

  it("says a failed Revoke: a workspace removed since, else as any accounts failure", () => {
    const text = (e: unknown) => revokeErrorText(e, "Google", messageOf);
    expect(text(failure(codes.invalidParams, "unknown workspace: dev"))).toBe("That workspace no longer exists.");
    expect(text(failure(codes.notFound, "x", { reason: "unknown-account" }))).toBe("This account is no longer connected.");
    expect(text(failure(codes.featureDisabled, "x", { flag: "connectedAccounts" }))).toBe("Connected accounts were turned off in Experimental.");
    expect(text(new Error("socket closed"))).toBe("socket closed");
  });
});

describe("the account card", () => {
  it("keeps the details in view on a plugin's card that grants reach, and on a careful card", () => {
    expect(detailsInView("notable", "plugin", "grants-reach")).toBe(true);
    expect(detailsInView("notable", "gate", "grants-reach")).toBe(false);
    expect(detailsInView("quiet", "plugin", "first-use")).toBe(false);
    expect(detailsInView("careful", "agent", "hard-to-undo")).toBe(true);
  });

  it("calls the words the plugin's own on its other cards only", () => {
    expect(pluginWhoText("Mail", undefined)).toContain("the words above are the plugin's own");
    expect(pluginWhoText("Mail", false)).toContain("the words above are the plugin's own");
    const account = pluginWhoText("Mail", true);
    expect(account).not.toContain("the words above are the plugin's own");
    expect(account).toContain("Papote wrote the words above, except the quoted reason");
    expect(account.startsWith("Mail asked")).toBe(true);
  });
});
