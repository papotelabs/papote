// @vitest-environment jsdom
// The sign-out question (ui/settings/accounts/SignOutDialog.tsx) and a provider's Advanced fold with
// the person's own client (ClientForm.tsx), drawn alone: what each sends, what it says after, and
// what it says when the call fails.

import type { AccountsSignOutResult } from "@bindings/AccountsSignOutResult";
import type { ProviderView } from "@bindings/ProviderView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { flushPending } from "../src/state/keptCells";
import { account, provider, use } from "./accountFixtures";

const fake = vi.hoisted(() => ({
  signOut: vi.fn<(account: string, revoke: boolean) => Promise<AccountsSignOutResult>>(),
  setClient: vi.fn<(provider: string, id: string, secret: string | null) => Promise<unknown>>(),
  clearClient: vi.fn<(provider: string) => Promise<unknown>>(),
  unlock: vi.fn(),
}));

vi.mock("../src/state/accounts", () => ({
  useAccounts: () => () => ({ status: "loading" }),
  connectAccount: vi.fn(),
  cancelConnect: vi.fn(),
  revokeGrant: vi.fn(),
  signOutAccount: fake.signOut,
  setClient: fake.setClient,
  clearClient: fake.clearClient,
}));
vi.mock("../src/state/unlockPrompt", () => ({ askUnlock: fake.unlock }));
vi.mock("../src/state/external", () => ({ openExternal: vi.fn(), openInSystemBrowser: vi.fn() }));
vi.mock("../src/state/client", () => ({
  // Any `on…` the stores subscribe with at import answers a stop function.
  connection: new Proxy<Record<string, unknown>>({ request: () => Promise.reject(new Error("no answer")) }, {
    get: (target, key: string) => target[key] ?? (() => () => {}),
  }),
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  useTopic: () => () => ({ status: "loading" }),
}));

const { SignOutDialog } = await import("../src/ui/settings/accounts/SignOutDialog");
const { ClientForm } = await import("../src/ui/settings/accounts/ClientForm");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
beforeEach(() => {
  fake.signOut.mockReset().mockResolvedValue({ revoked: true, words: null, grantsRemoved: 0 });
  fake.setClient.mockReset().mockResolvedValue({});
  fake.clearClient.mockReset().mockResolvedValue({});
  fake.unlock.mockReset();
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const flush = () => new Promise((r) => setTimeout(r, 0));
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
const q = <T extends Element = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const press = async (sel: string) => { q<HTMLButtonElement>(sel)?.click(); await flush(); };
const inputOf = (sel: string): HTMLInputElement => {
  const el = q(sel);
  const input = el instanceof HTMLInputElement ? el : el?.querySelector("input");
  if (!input) throw new Error(`no input at ${sel}`);
  return input;
};
const type = (sel: string, value: string) => {
  const input = inputOf(sel);
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
};

describe("the sign-out question", () => {
  function draw(accountOver = {}, onSaid = vi.fn(), onClose = vi.fn()) {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(
      () => createComponent(SignOutDialog, { open: true, account: account(accountOver), provider: provider(), onClose, onSaid }),
      host,
    );
    return { onSaid, onClose };
  }

  it("says what is lost: the plugins using the account, and that Papote forgets the sign-in", () => {
    draw({ usedBy: [use(), use({ plugin: "cal", pluginName: "Calendar", workspace: "ops", workspaceName: "Ops" })] });
    const text = q("[data-dialog='account-sign-out']")?.textContent ?? "";
    expect(text).toContain("Sign out of ana@example.com?");
    expect(text).toContain("Every plugin that uses it loses it, in every workspace.");
    expect(text).toContain("Used now by: Mail in Dev and Calendar in Ops.");
    expect(text).toContain("Papote forgets its sign-in.");
  });

  it("says no plugin uses it when none does", () => {
    draw();
    expect(q("[data-dialog='account-sign-out']")?.textContent).toContain("No plugin uses it now.");
  });

  it("signs out and asks the provider too by default, saying how many plugins lost it", async () => {
    fake.signOut.mockResolvedValue({ revoked: true, words: null, grantsRemoved: 2 });
    const { onSaid, onClose } = draw();
    expect(inputOf("[data-field='account-revoke']").checked).toBe(true);
    await press("[data-action='account-sign-out-confirm']");
    expect(fake.signOut).toHaveBeenCalledWith("acc_1", true);
    expect(onSaid).toHaveBeenCalledWith("Signed out of ana@example.com. 2 plugins lost it.");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("says one plugin in the singular", async () => {
    fake.signOut.mockResolvedValue({ revoked: true, words: null, grantsRemoved: 1 });
    const { onSaid } = draw();
    await press("[data-action='account-sign-out-confirm']");
    expect(onSaid).toHaveBeenCalledWith("Signed out of ana@example.com. 1 plugin lost it.");
  });

  it("keeps the provider's access when the box is unticked, and says no plugin lost it", async () => {
    const { onSaid } = draw();
    inputOf("[data-field='account-revoke']").click();
    await flush();
    await press("[data-action='account-sign-out-confirm']");
    expect(fake.signOut).toHaveBeenCalledWith("acc_1", false);
    expect(onSaid).toHaveBeenCalledWith("Signed out of ana@example.com.");
  });

  it("adds why the provider did not withdraw access", async () => {
    fake.signOut.mockResolvedValue({ revoked: false, words: "Remove it in your Google account.", grantsRemoved: 0 });
    const { onSaid } = draw();
    await press("[data-action='account-sign-out-confirm']");
    expect(onSaid).toHaveBeenCalledWith("Signed out of ana@example.com. Papote's access at Google was not withdrawn: Remove it in your Google account.");
  });

  it("stays open and says why when the sign-out fails, then lets the person try again", async () => {
    fake.signOut.mockRejectedValueOnce(new Error("offline"));
    const { onSaid, onClose } = draw();
    await press("[data-action='account-sign-out-confirm']");
    expect(q("[role='alert']")?.textContent).toContain("offline");
    expect(onClose).not.toHaveBeenCalled();
    expect(onSaid).not.toHaveBeenCalled();
    expect(q<HTMLButtonElement>("[data-action='account-sign-out-confirm']")?.disabled).toBe(false);
    await press("[data-action='account-sign-out-confirm']");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("opens the unlock prompt when the store is locked", async () => {
    fake.signOut.mockRejectedValue(new RpcFailure({ code: codes.conflict, message: "locked", data: { reason: "locked" } }));
    draw();
    await press("[data-action='account-sign-out-confirm']");
    expect(fake.unlock).toHaveBeenCalledTimes(1);
    expect(q("[role='alert']")?.textContent).toContain("The secret store is locked.");
  });

  it("shows Signing out… and ignores a second press while the call runs", async () => {
    let done: (v: AccountsSignOutResult) => void = () => {};
    fake.signOut.mockReturnValue(new Promise((r) => { done = r; }));
    const { onClose } = draw();
    await press("[data-action='account-sign-out-confirm']");
    const confirm = q<HTMLButtonElement>("[data-action='account-sign-out-confirm']");
    expect(confirm?.textContent).toBe("Signing out…");
    expect(confirm?.disabled).toBe(true);
    confirm?.click();
    await press("[data-action='account-sign-out-cancel']");
    expect(fake.signOut).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
    done({ revoked: true, words: null, grantsRemoved: 0 });
    await flush();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes with Cancel and signs nothing out", async () => {
    const { onClose } = draw();
    await press("[data-action='account-sign-out-cancel']");
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(fake.signOut).not.toHaveBeenCalled();
  });
});

describe("a provider's own client", () => {
  function draw(over: Partial<ProviderView> = {}) {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ClientForm, { provider: provider(over) }), host);
  }
  const said = () => q("[data-part='own-client'] output")?.textContent;

  it("starts collapsed with the saved client id in its field and no secret field", () => {
    draw({ ownClient: true, clientId: "id-7" });
    expect(q<HTMLDetailsElement>("[data-part='own-client']")?.open).toBe(false);
    expect(inputOf("[data-field='client-id']").value).toBe("id-7");
    expect(q("[data-field='client-secret']")).toBeNull();
    expect(q("summary")?.textContent).toContain("Your own client is set.");
  });

  it("shows no Remove and no 'set' mark without a client of one's own", () => {
    draw();
    expect(q("[data-action='client-remove']")).toBeNull();
    expect(q("summary")?.textContent).not.toContain("Your own client is set.");
  });

  it("saves the typed client id, trimmed, without a secret", async () => {
    draw();
    type("[data-field='client-id']", "  my-id  ");
    await press("[data-action='client-save']");
    expect(fake.setClient).toHaveBeenCalledWith("google", "my-id", null);
    expect(said()).toBe("Saved.");
  });

  it("asks for the id when it is empty, and sends nothing", async () => {
    draw();
    type("[data-field='client-id']", "   ");
    await press("[data-action='client-save']");
    expect(q("[data-part='client-error']")?.textContent).toContain("Enter the client id.");
    expect(fake.setClient).not.toHaveBeenCalled();
  });

  it("reads the secret once when Save is pressed, and empties its field", async () => {
    draw({ needsClientSecret: true });
    type("[data-field='client-id']", "id-1");
    type("[data-field='client-secret']", "s3cret");
    await press("[data-action='client-save']");
    expect(fake.setClient).toHaveBeenCalledWith("google", "id-1", "s3cret");
    expect(inputOf("[data-field='client-secret']").value).toBe("");
    expect(inputOf("[data-field='client-secret']").getAttribute("type")).toBe("password");
  });

  /** The hint a field names with `aria-describedby`: under it, never cut as a placeholder was. */
  const hintOf = (sel: string) => document.getElementById(inputOf(sel).getAttribute("aria-describedby") ?? "")?.textContent;

  it("asks for a secret when one is saved already, and says an empty field keeps it", async () => {
    draw({ ownClient: true, clientId: "id-1", clientSecretSet: true });
    expect(hintOf("[data-field='client-secret']")).toBe("Saved. Leave empty to keep it.");
    await press("[data-action='client-save']");
    expect(fake.setClient).toHaveBeenCalledWith("google", "id-1", null);
  });

  it("says what each field takes in a hint under it, with no placeholder to be cut", () => {
    draw({ needsClientSecret: true });
    expect(hintOf("[data-field='client-id']")).toBe("From the provider's developer console.");
    expect(hintOf("[data-field='client-secret']")).toBe("Kept in the secret store.");
    expect(inputOf("[data-field='client-id']").placeholder).toBe("");
    expect(inputOf("[data-field='client-secret']").placeholder).toBe("");
  });

  it("says why saving failed, then clears the error on the next try", async () => {
    fake.setClient.mockRejectedValueOnce(new Error("rejected"));
    draw();
    type("[data-field='client-id']", "id-1");
    await press("[data-action='client-save']");
    expect(q("[data-part='client-error']")?.textContent).toContain("rejected");
    expect(said()).toBe("");
    await press("[data-action='client-save']");
    expect(q("[data-part='client-error']")).toBeNull();
    expect(said()).toBe("Saved.");
  });

  it("removes the client and says so", async () => {
    draw({ ownClient: true, clientId: "id-1" });
    await press("[data-action='client-remove']");
    expect(fake.clearClient).toHaveBeenCalledWith("google");
    expect(said()).toBe("Removed.");
  });

  it("says why removing failed", async () => {
    fake.clearClient.mockRejectedValue(new Error("nope"));
    draw({ ownClient: true, clientId: "id-1" });
    await press("[data-action='client-remove']");
    expect(q("[data-part='client-error']")?.textContent).toContain("nope");
  });

  it("shows Saving… and ignores a second Save while the call runs", async () => {
    let done: (v: unknown) => void = () => {};
    fake.setClient.mockReturnValue(new Promise((r) => { done = r; }));
    draw();
    type("[data-field='client-id']", "id-1");
    await press("[data-action='client-save']");
    const save = q<HTMLButtonElement>("[data-action='client-save']");
    expect(save?.textContent).toBe("Saving…");
    expect(save?.disabled).toBe(true);
    save?.click();
    await flush();
    expect(fake.setClient).toHaveBeenCalledTimes(1);
    done({});
    await flush();
    expect(save?.textContent).toBe("Save");
  });

  it("keeps the client id typed and the open fold on this machine, never the secret", () => {
    const secret = ["kept", "never", String(Date.now())].join("-");
    draw({ needsClientSecret: true });
    q<HTMLDetailsElement>("[data-part='own-client']")?.setAttribute("open", "");
    q("[data-part='own-client']")?.dispatchEvent(new Event("toggle"));
    type("[data-field='client-id']", "typed-id");
    type("[data-field='client-secret']", secret);
    flushPending();
    const stored = Object.keys(localStorage).map((k) => localStorage.getItem(k) ?? "").join("\n");
    expect(stored.includes("typed-id")).toBe(true);
    expect(stored.includes(secret)).toBe(false);
    dispose?.();
    draw({ needsClientSecret: true });
    expect(q<HTMLDetailsElement>("[data-part='own-client']")?.open).toBe(true);
    expect(inputOf("[data-field='client-id']").value).toBe("typed-id");
    expect(inputOf("[data-field='client-secret']").value).toBe("");
  });
});
