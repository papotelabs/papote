// The Email tab against a stand-in shell and backend: the mailboxes it lists, an empty list, a
// problem with the accounts, a failed read, Refresh, the backend's `changed` event, and the
// answer's check.

import { afterEach, describe, expect, it, vi } from "vitest";
import { overviewOf, statusLook } from "../views/model.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";

const OVERVIEW = {
  accounts: [
    { account: "google/me@gmail.com", provider: "google", label: "Me", status: "ready", scopes: ["gmail.readonly"] },
    { account: "microsoft/me@outlook.com", provider: "microsoft", label: "", status: "needsSignIn", scopes: [] },
    { account: "imap/1", provider: "imap", label: "Home", host: "mail.example.org", port: 993, user: "ann" },
  ],
};

let shell: FakeShell;

async function start(handlers: Record<string, Handler>) {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/email.ts");
  shell.init("shell.tab", {});
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const rows = (): string[] => shell.one("ui-table", { label: "Mailboxes" }).children.map((id) => shell.textOf(shell.nodes.get(id)!));
const hrefs = (): string[] => shell.all("ui-link").map((l) => String(l.props.href));

afterEach(() => vi.clearAllTimers());

describe("the Email tab", () => {
  it("lists each mailbox with its provider, account and state", async () => {
    await start({ overview: () => OVERVIEW });
    expect(rows()).toEqual([
      "Me Gmail google/me@gmail.com Ready",
      "microsoft/me@outlook.com Microsoft microsoft/me@outlook.com Sign in again",
      "Home mail.example.org:993 IMAP imap/1 Password in the secret store",
    ]);
    expect(shell.text()).not.toMatch(/[{}]/);
    expect(String(shell.one("ui-page-header").props.meta)).toContain("never sends");
  });

  it("says how to connect a mailbox, with links to the accounts, the flag and the settings", async () => {
    await start({ overview: () => ({ accounts: [] }) });
    expect(shell.one("ui-empty").props.title).toBe("No mailbox yet");
    expect(hrefs()).toEqual([
      "https://myaccount.google.com/signinoptions/two-step-verification",
      "https://myaccount.google.com/apppasswords",
      "papote:settings/plugins/plugin/email",
      "papote:settings/security/connected-accounts",
      "papote:settings/experimental",
      "papote:settings/plugins/plugin/email",
    ]);
  });

  it("says how to read Gmail with an app password, in three steps, before the other ways", async () => {
    await start({ overview: () => ({ accounts: [] }) });
    const headings = shell.all("ui-heading").map((h) => shell.textOf(h));
    expect(headings).toEqual(["Mailboxes", "Read Gmail", "Connect a mailbox"]);
    const panel = shell.one("ui-panel", { label: "Read Gmail" });
    const words = shell.textOf(panel).replace(/\s+/g, " ");
    expect(words).toContain("1. Turn on 2-Step Verification on your Google account.");
    expect(words).toContain("2. Create an app password at myaccount.google.com/apppasswords .");
    expect(words).toContain("3. In the Email plugin's settings , pick Gmail as an IMAP server's provider, type your Gmail address and paste the app password.");
    expect(words).not.toMatch(/[{}]/);
  });

  it("still shows the Gmail steps when the mailboxes could not be read", async () => {
    await start({ overview: () => { throw new Error("stopping"); } });
    expect(shell.all("ui-error-state")).toHaveLength(1);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Read Gmail", "Connect a mailbox"]);
  });

  it("says in one plain sentence that connected accounts are off, with a link, and still lists the IMAP servers", async () => {
    const problem = "refused by the Papote sandbox: connected accounts are off in Papote (Settings › Experimental › Connected accounts): no plugin reaches an account meanwhile";
    await start({ overview: () => ({ accounts: [OVERVIEW.accounts[2]], problem, problemCode: "accounts-off" }) });
    const callout = shell.one("ui-callout");
    // textOf joins the text and the link's words with spaces.
    expect(shell.textOf(callout).replace(/\s+/g, " ")).toBe("Gmail through Google's API and Microsoft need connected accounts, an experimental feature that is off. Turn it on in Settings › Experimental . Gmail with an app password does not need it.");
    expect(shell.text()).not.toContain("refused by the Papote sandbox");
    // The callout's link first, then the "Read Gmail" and "Connect a mailbox" cards'.
    expect(hrefs()[0]).toBe("papote:settings/experimental");
    expect(hrefs()).toHaveLength(7);
    expect(rows()).toEqual(["Home mail.example.org:993 IMAP imap/1 Password in the secret store"]);
  });

  it("shows any other problem with the accounts once, in the backend's words, beside the IMAP servers", async () => {
    await start({ overview: () => ({ accounts: [OVERVIEW.accounts[2]], problem: "the secret store is locked; ask the person to unlock it", problemCode: "store-locked" }) });
    expect(shell.textOf(shell.one("ui-callout"))).toBe("the secret store is locked; ask the person to unlock it");
    expect(rows()).toHaveLength(1);
  });

  it("says a failed read and an answer that is not an overview", async () => {
    await start({ overview: () => { throw new Error("Papote is stopping"); } });
    expect(String(shell.one("ui-error-state").props.title)).toBe("Could not read the mailboxes: Papote is stopping");
    await start({ overview: () => ({ nope: true }) });
    expect(String(shell.one("ui-error-state").props.title)).toContain("answered something else");
  });

  it("reads again on Refresh and when the backend says something changed", async () => {
    let n = 0;
    await start({ overview: () => (++n === 1 ? { accounts: [] } : OVERVIEW) });
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await shell.settle();
    expect(rows()).toHaveLength(3);
    shell.viewEvent("changed");
    await shell.settle();
    expect(shell.calls).toHaveLength(3);
    expect(shell.one("ui-page-toolbar").props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
  });

  it("draws again when the locale changes", async () => {
    await start({ overview: () => OVERVIEW });
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.refused).toEqual([]);
  });
});

describe("the overview's check", () => {
  it("drops an entry it cannot read and keeps the others", () => {
    const got = overviewOf({ accounts: [{ account: "x", provider: "yahoo" }, { provider: "google" }, "odd", OVERVIEW.accounts[0]] });
    expect(got).toEqual({ mailboxes: [{ account: "google/me@gmail.com", provider: "google", label: "Me", status: "ready" }] });
    expect(overviewOf(null)).toBeNull();
    expect(overviewOf({ accounts: "no" })).toBeNull();
    expect(overviewOf({ accounts: [{ account: "imap/2", provider: "imap", host: "h" }] })?.mailboxes[0]?.server).toBe("h");
    expect(overviewOf({ accounts: [], problem: "off", problemCode: "accounts-off" })).toEqual({ mailboxes: [], problem: "off", problemCode: "accounts-off" });
    expect(overviewOf({ accounts: [], problem: 1, problemCode: 2 })).toEqual({ mailboxes: [] });
  });

  it("gives each state its look", () => {
    const look = (status?: string) => statusLook({ account: "a", provider: "google", label: "a", ...(status ? { status } : {}) }).state;
    expect([look("ready"), look("expiresSoon"), look("connecting"), look("missingScopes"), look()]).toEqual(["succeeded", "running", "running", "failed", "failed"]);
    expect(statusLook({ account: "imap/1", provider: "imap", label: "x" }).state).toBe("idle");
  });
});
