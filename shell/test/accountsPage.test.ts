// @vitest-environment jsdom
// Settings › Connected accounts, drawn (ui/settings/accounts/ConnectedAccounts.tsx, ProviderGroup.tsx,
// AccountRow.tsx, UsedBy.tsx, connect.ts): the page's states, a provider's Connect and the wait for the
// browser, an account's row and its Used by with Revoke. The calls and the topic are faked.

import type { AccountsSnapshot } from "@bindings/AccountsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { account, provider, use } from "./accountFixtures";

const fake = vi.hoisted(() => ({
  topic: vi.fn<(value: unknown) => void>(),
  secretTopic: vi.fn<(value: unknown) => void>(),
  connect: vi.fn<(provider: string, account: string | null) => Promise<{ address: string }>>(),
  cancel: vi.fn<(provider: string) => Promise<void>>(),
  revoke: vi.fn<(params: unknown) => Promise<unknown>>(),
  open: vi.fn<(url: string) => Promise<string>>(),
  unlock: vi.fn(),
}));

vi.mock("../src/state/accounts", async () => {
  const { createSignal } = await import("solid-js");
  const [topic, setTopic] = createSignal<unknown>({ status: "loading" });
  fake.topic.mockImplementation((value) => { setTopic(value); });
  return {
    useAccounts: () => topic,
    connectAccount: fake.connect,
    cancelConnect: fake.cancel,
    revokeGrant: fake.revoke,
    signOutAccount: vi.fn(),
    setClient: vi.fn(),
    clearClient: vi.fn(),
  };
});
vi.mock("../src/state/secrets", async () => {
  const { createSignal } = await import("solid-js");
  const [topic, setTopic] = createSignal<unknown>({ status: "ready", data: { status: { locked: false } } });
  fake.secretTopic.mockImplementation((value) => { setTopic(value); });
  return { useSecrets: () => topic };
});
vi.mock("../src/state/unlockPrompt", () => ({ askUnlock: fake.unlock }));
// A sign-in page opens in the system browser, never the Browser tab: `openInSystemBrowser` alone.
vi.mock("../src/state/external", () => ({ openInSystemBrowser: fake.open, openExternal: () => { throw new Error("a sign-in page went to openExternal"); } }));
vi.mock("../src/state/client", async () => {
  const { createSignal } = await import("solid-js");
  const [connecting] = createSignal<unknown>({ status: "loading" });
  return {
    // Any `on…` the stores subscribe with at import answers a stop function.
    connection: new Proxy<Record<string, unknown>>({ request: () => Promise.reject(new Error("no answer")) }, {
      get: (target, key: string) => target[key] ?? (() => () => {}),
    }),
    messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
    useTopic: () => connecting,
  };
});

const { ConnectedAccounts } = await import("../src/ui/settings/accounts/ConnectedAccounts");
const { ProviderGroup } = await import("../src/ui/settings/accounts/ProviderGroup");
const { connects } = await import("../src/ui/settings/accounts/connect");
const { takeFlags } = await import("../src/state/experimental");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
beforeEach(() => {
  fake.connect.mockReset().mockResolvedValue({ address: "https://login.example/auth" });
  fake.cancel.mockReset().mockResolvedValue(undefined);
  fake.revoke.mockReset().mockResolvedValue({ removed: true });
  fake.open.mockReset().mockResolvedValue("opened");
  fake.unlock.mockReset();
  fake.secretTopic({ status: "ready", data: { status: { locked: false } } });
  takeFlags({ remoteMarketplace: false, updates: false, connectedAccounts: true });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  connects.observe([]);
});

const flush = () => new Promise((r) => setTimeout(r, 0));
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
const q = <T extends Element = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const press = async (sel: string) => { q<HTMLButtonElement>(sel)?.click(); await flush(); };

function drawPage(snapshot?: AccountsSnapshot) {
  if (snapshot !== undefined) fake.topic({ status: "ready", data: snapshot });
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConnectedAccounts, {}), host);
}

describe("the page's states", () => {
  it("says it is loading while the topic has no data", () => {
    fake.topic({ status: "loading" });
    drawPage();
    expect(document.body.textContent).toContain("Loading the accounts…");
    expect(q("[data-provider]")).toBeNull();
  });

  it("says why the list failed, with a Retry that is pressable", async () => {
    fake.topic({ status: "error", error: "boom" });
    drawPage();
    expect(q("[data-view-error='accounts']")?.textContent).toContain("The accounts could not be listed: boom");
    await press("[data-action='accounts-retry']");
    expect(q("[data-view-error='accounts']")).not.toBeNull();
  });

  it("says no provider is offered when the catalogue is empty", () => {
    drawPage({ providers: [], accounts: [] });
    expect(q("[data-empty='providers']")?.textContent).toBe("No provider is offered.");
  });

  it("draws one group per provider, its accounts by label, and an empty one says so", () => {
    drawPage({
      providers: [provider(), provider({ id: "microsoft", name: "Microsoft" })],
      accounts: [account({ id: "acc_b", label: "bob@example.com" }), account({ id: "acc_a", label: "ana@example.com" })],
    });
    expect(qa("[data-provider]").map((s) => s.dataset.provider)).toEqual(["google", "microsoft"]);
    expect(qa("[data-provider='google'] [data-account]").map((li) => li.dataset.account)).toEqual(["acc_a", "acc_b"]);
    expect(q("[data-provider='microsoft'] [data-empty='accounts']")?.textContent).toBe("No Microsoft account yet.");
  });

  it("shows the locked banner while the store is locked, Unlock asks for the password, and the badges say locked", async () => {
    fake.secretTopic({ status: "ready", data: { status: { locked: true } } });
    drawPage({ providers: [provider()], accounts: [account()] });
    expect(q("[data-accounts-locked]")).not.toBeNull();
    expect(q("[data-badge]")?.dataset.badge).toBe("locked");
    await press("[data-action='unlock-store']");
    expect(fake.unlock).toHaveBeenCalledTimes(1);
  });

  it("keeps no banner while the store is open, and follows a change of the topic", async () => {
    drawPage({ providers: [provider()], accounts: [account()] });
    expect(q("[data-accounts-locked]")).toBeNull();
    fake.topic({ status: "ready", data: { providers: [provider()], accounts: [account(), account({ id: "acc_2", label: "zed@example.com" })] } });
    await flush();
    expect(qa("[data-account]")).toHaveLength(2);
  });
});

describe("a provider's Connect and the wait for the browser", () => {
  const one = (over = {}) => ({ providers: [provider(over)], accounts: [] });

  it("connects, opens the address, then shows the wait with Open the page again and Cancel", async () => {
    drawPage(one());
    await press("[data-action='account-connect']");
    expect(fake.connect).toHaveBeenCalledWith("google", null);
    expect(fake.open).toHaveBeenCalledWith("https://login.example/auth");
    expect(q("[data-account-wait]")?.dataset.accountWait).toBe("waiting");
    expect(q("[data-account-wait]")?.textContent).toContain("Finish signing in through your browser");
    expect(q<HTMLButtonElement>("[data-action='account-connect']")?.disabled).toBe(true);

    await press("[data-action='account-reopen']");
    expect(fake.open).toHaveBeenCalledTimes(2);

    await press("[data-action='account-cancel']");
    expect(fake.cancel).toHaveBeenCalledWith("google");
    expect(q("[data-account-wait]")).toBeNull();
    expect(q<HTMLButtonElement>("[data-action='account-connect']")?.disabled).toBe(false);
  });

  it("says it is opening the page while the server has not answered", async () => {
    fake.connect.mockReturnValue(new Promise(() => {}));
    drawPage(one({ id: "meta", name: "Meta" }));
    await press("[data-action='account-connect']");
    expect(q("[data-account-wait]")?.dataset.accountWait).toBe("starting");
    expect(q("[data-account-wait]")?.textContent).toContain("Opening the sign-in page…");
    expect(q("[data-action='account-reopen']")).toBeNull();
  });

  it("shows the wait of a sign-in another window started, which Cancel ends", async () => {
    drawPage(one({ connecting: true }));
    expect(q("[data-account-wait]")?.dataset.accountWait).toBe("elsewhere");
    expect(q("[data-account-wait]")?.textContent).toContain("A Google sign-in is waiting for the browser.");
    expect(q("[data-action='account-reopen']")).toBeNull();
    await press("[data-action='account-cancel']");
    expect(fake.cancel).toHaveBeenCalledWith("google");
  });

  it("says why a failed start failed, in the group", async () => {
    fake.connect.mockRejectedValue(new Error("no network"));
    drawPage(one({ id: "microsoft", name: "Microsoft" }));
    await press("[data-action='account-connect']");
    expect(q("[data-part='connect-error']")?.textContent).toContain("no network");
    expect(q("[data-account-wait]")).toBeNull();
  });

  it("opens the unlock prompt when the store is locked", async () => {
    fake.connect.mockRejectedValue(new RpcFailure({ code: codes.conflict, message: "locked", data: { reason: "locked" } }));
    drawPage(one({ id: "meta", name: "Meta" }));
    await press("[data-action='account-connect']");
    expect(fake.unlock).toHaveBeenCalledTimes(1);
    expect(q("[data-part='connect-error']")?.textContent).toContain("The secret store is locked.");
  });

  it("ends the wait with the refused-address words when the address is not https", async () => {
    fake.open.mockResolvedValue("refused");
    drawPage(one());
    await press("[data-action='account-connect']");
    expect(q("[data-part='connect-error']")?.textContent).toContain("only https addresses");
    expect(fake.cancel).toHaveBeenCalledWith("google");
    expect(q("[data-account-wait]")).toBeNull();
  });

  it("ends the wait with the browser-failed words when the browser cannot open", async () => {
    fake.open.mockResolvedValue("failed");
    drawPage(one());
    await press("[data-action='account-connect']");
    expect(q("[data-part='connect-error']")?.textContent).toContain("The browser could not be opened.");
  });

  it("disables Connect and says what to enter when the provider needs the person's own client", () => {
    drawPage(one({ needsOwnClient: true, words: "Enter the Meta app id first." }));
    expect(q<HTMLButtonElement>("[data-action='account-connect']")?.disabled).toBe(true);
    expect(q("[data-part='needs-own-client']")?.textContent).toBe("Enter the Meta app id first.");
  });

  it("falls back to the stock sentence for a provider that needs a client without words", () => {
    drawPage(one({ needsOwnClient: true }));
    expect(q("[data-part='needs-own-client']")?.textContent).toContain("Google needs your own client before it can connect");
  });

  it("notes how the last sign-in ended", () => {
    drawPage(one({ id: "meta", name: "Meta", lastConnect: { connected: false, account: null, missingScopes: [], refusal: "failed", words: "The code expired." } }));
    expect(q("[data-part='last-connect']")?.textContent).toBe("The last sign-in did not finish: The code expired.");
  });

  it("notes the scopes the provider did not grant", () => {
    drawPage(one({ id: "meta", name: "Google", lastConnect: { connected: true, account: "acc_1", missingScopes: ["calendar"], refusal: null, words: null } }));
    expect(q("[data-part='last-connect']")?.textContent).toBe("Connected, but Google did not grant everything asked: see your calendar.");
  });

  it("ends the wait when the topic shows the provider no longer connecting", async () => {
    const group = { provider: provider({ id: "google", connecting: false }), accounts: [] };
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ProviderGroup, { group, locked: false, onSaid: () => {} }), host);
    await press("[data-action='account-connect']");
    expect(q("[data-account-wait]")).not.toBeNull();
    connects.observe([provider({ connecting: true })]);
    connects.observe([provider({ connecting: false })]);
    await flush();
    expect(q("[data-account-wait]")).toBeNull();
  });
});

describe("an account's row", () => {
  const row = (over = {}, prov = {}) => ({ providers: [provider(prov)], accounts: [account(over)] });

  it("shows its mark, label, what it lets plugins do and its badge", () => {
    drawPage(row());
    const li = q("[data-account='acc_1']");
    expect(li?.textContent).toContain("ana@example.com");
    expect(q("[data-part='scopes']")?.textContent).toBe("Read your email");
    expect(q("[data-badge]")?.dataset.badge).toBe("ready");
    expect(q("[data-badge]")?.textContent).toBe("Connected");
    expect(q("[data-part='scopes-missing']")).toBeNull();
    expect(q("[data-part='status-words']")).toBeNull();
  });

  it("says the scopes still missing and the status words", () => {
    drawPage(row({ status: "missingScopes", scopesWanted: ["calendar"], words: "Reconnect to grant the calendar." }));
    expect(q("[data-part='scopes-missing']")?.textContent).toBe("Not granted yet: see your calendar");
    expect(q("[data-part='status-words']")?.textContent).toBe("Reconnect to grant the calendar.");
    expect(q("[data-badge]")?.textContent).toBe("Needs more access");
  });

  it("says only the name and email when no scope is in the catalogue", () => {
    drawPage(row({ scopes: ["openid", "email"] }));
    expect(q("[data-part='scopes']")?.textContent).toBe("Your name and email only");
  });

  it("makes Reconnect the main button when the account must sign in again", () => {
    drawPage(row({ status: "needsSignIn" }));
    expect(q("[data-badge]")?.textContent).toBe("Sign in again");
    expect(q("[data-action='account-reconnect']")).not.toBeNull();
  });

  it("reconnects the account: the connect call carries its id", async () => {
    drawPage(row({ status: "needsSignIn" }));
    await press("[data-action='account-reconnect']");
    expect(fake.connect).toHaveBeenCalledWith("google", "acc_1");
    expect(fake.open).toHaveBeenCalledWith("https://login.example/auth");
  });

  it("disables Reconnect while a sign-in waits and when the provider needs its own client", () => {
    drawPage(row({}, { needsOwnClient: true }));
    expect(q<HTMLButtonElement>("[data-action='account-reconnect']")?.disabled).toBe(true);
    dispose?.();
    document.body.innerHTML = "";
    drawPage(row({}, { connecting: true }));
    expect(q<HTMLButtonElement>("[data-action='account-reconnect']")?.disabled).toBe(true);
  });

  it("opens the sign-out question and closes it with Cancel", async () => {
    drawPage(row());
    const dialog = q<HTMLDialogElement>("[data-dialog='account-sign-out']");
    expect(dialog?.open).toBe(false);
    await press("[data-action='account-sign-out']");
    expect(dialog?.open).toBe(true);
    expect(dialog?.textContent).toContain("Sign out of ana@example.com?");
    await press("[data-action='account-sign-out-cancel']");
    expect(dialog?.open).toBe(false);
  });
});

describe("an account's Used by", () => {
  const withUses = () => ({
    providers: [provider()],
    accounts: [account({ usedBy: [use(), use({ workspace: "ops", workspaceName: "Ops", plugin: "cal", pluginName: "Calendar" })] })],
  });

  it("says no plugin uses an account without a use", () => {
    drawPage({ providers: [provider()], accounts: [account()] });
    expect(q("[data-part='used-none']")?.textContent).toBe("No plugin uses this account.");
    expect(q("[data-part='used-by']")).toBeNull();
  });

  it("lists each plugin with its workspace, keyed by workspace and plugin", () => {
    drawPage(withUses());
    expect(qa("[data-use]").map((li) => li.dataset.use)).toEqual(["dev/mail", "ops/cal"]);
    expect(q("[data-use='dev/mail']")?.textContent).toContain("Mail · Dev");
    expect(q("[data-use='ops/cal'] [data-action='account-revoke-grant']")?.getAttribute("aria-label")).toBe("Revoke ana@example.com from Calendar in Ops");
  });

  it("revokes one use with no confirm, and shows Revoking… while it is asked", async () => {
    let done: (v: unknown) => void = () => {};
    fake.revoke.mockReturnValue(new Promise((r) => { done = r; }));
    drawPage(withUses());
    await press("[data-use='dev/mail'] [data-action='account-revoke-grant']");
    expect(fake.revoke).toHaveBeenCalledWith({ account: "acc_1", plugin: "mail", workspace: "dev" });
    const button = q<HTMLButtonElement>("[data-use='dev/mail'] [data-action='account-revoke-grant']");
    expect(button?.disabled).toBe(true);
    expect(button?.textContent).toBe("Revoking…");
    expect(q<HTMLButtonElement>("[data-use='ops/cal'] [data-action='account-revoke-grant']")?.disabled).toBe(false);
    done({ removed: true });
    await flush();
    expect(button?.disabled).toBe(false);
    expect(button?.textContent).toBe("Revoke");
  });

  it("says why a revoke failed under the list", async () => {
    fake.revoke.mockRejectedValue(new RpcFailure({ code: codes.invalidParams, message: "x" }));
    drawPage(withUses());
    await press("[data-use='dev/mail'] [data-action='account-revoke-grant']");
    expect(q("[data-part='revoke-error']")?.textContent).toContain("That workspace no longer exists.");
  });

  it("turns the flag off when the revoke meets a -32008 refusal", async () => {
    fake.revoke.mockRejectedValue(new RpcFailure({ code: codes.featureDisabled, message: "off", data: { flag: "connectedAccounts" } }));
    drawPage(withUses());
    await press("[data-use='dev/mail'] [data-action='account-revoke-grant']");
    expect(q("[data-part='revoke-error']")?.textContent).toContain("Connected accounts were turned off in Experimental.");
    const { connectedAccountsOn } = await import("../src/state/experimental");
    expect(connectedAccountsOn()).toBe(false);
  });
});
