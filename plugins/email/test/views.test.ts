// The Email tab against a stand-in shell and backend: the mailboxes it lists, no mailbox (the "not
// set up" state), a problem with the accounts, a failed read told in a toast, Refresh, the
// backend's `changed` event, and the answer's check.

import { afterEach, describe, expect, it, vi } from "vitest";
import { overviewOf, statusLook } from "../views/model.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadEmail.ts";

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
const toasts = () => shell.sent("toast") as unknown as { id: string; text: string; tone?: string; action?: { label: string } }[];
/** A failure drawn in the layout, which the tab never does. */
const reds = () => [...shell.all("ui-error-state"), ...shell.all("ui-text", { tone: "danger" }), ...shell.all("ui-callout", { tone: "danger" })];
const press = async (key: string) => {
  shell.event(shell.one("ui-page-toolbar"), "press", { key });
  await shell.settle();
};

afterEach(() => vi.clearAllTimers());

describe("the Email tab", () => {
  it("lists each mailbox with its provider, account and state, and where to change the servers", async () => {
    await start({ overview: () => OVERVIEW });
    expect(rows()).toEqual([
      "Me Gmail google/me@gmail.com Ready",
      "microsoft/me@outlook.com Microsoft microsoft/me@outlook.com Sign in again",
      "Home mail.example.org:993 IMAP imap/1 Password in the secret store",
    ]);
    expect(shell.text()).not.toMatch(/[{}]/);
    expect(String(shell.one("ui-page-header").props.meta)).toContain("never sends");
    expect(hrefs()).toEqual(["papote:settings/plugins/plugin/email"]);
    expect(shell.all("ui-heading")).toEqual([]);
  });

  it("shows no mailbox as a state: the settings as the one action, an account link, and the Gmail steps", async () => {
    await start({ overview: () => ({ accounts: [] }) });
    const empty = shell.one("ui-empty");
    expect(empty.props).toMatchObject({ icon: "mail", title: "No mailbox connected" });
    const button = shell.one("ui-button", { tone: "primary" });
    expect(shell.textOf(button)).toBe("Add a mail server");
    shell.event(button, "press");
    await shell.settle();
    expect(shell.sent("navigate").map((m) => m.route)).toEqual(["papote:settings/plugins/plugin/email"]);
    expect(hrefs()).toEqual([
      "papote:settings/security/connected-accounts",
      "https://myaccount.google.com/signinoptions/two-step-verification",
      "https://myaccount.google.com/apppasswords",
    ]);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Gmail with an app password"]);
    expect(shell.text()).toContain("Folders are opened read only");
    expect([...shell.all("ui-callout"), ...reds(), ...toasts()]).toEqual([]);
  });

  it("sends the account link to Settings › Experimental while connected accounts are off, with no warning", async () => {
    const problem = "refused by the Papote sandbox: connected accounts are off";
    await start({ overview: () => ({ accounts: [], problem, problemCode: "accounts-off" }) });
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.text()).not.toContain("refused by the Papote sandbox");
    expect(hrefs()[0]).toBe("papote:settings/experimental");
    expect(shell.textOf(shell.all("ui-link")[0]!)).toBe("Turn on connected accounts to use a Google or Microsoft account");
  });

  it("shows any other problem with the accounts once, in the backend's words, beside the IMAP servers", async () => {
    await start({ overview: () => ({ accounts: [OVERVIEW.accounts[2]], problem: "the secret store is locked; ask the person to unlock it", problemCode: "store-locked" }) });
    expect(shell.textOf(shell.one("ui-callout", { tone: "warning" }))).toBe("the secret store is locked; ask the person to unlock it");
    expect(rows()).toHaveLength(1);
  });

  it("says it is reading while nothing was read yet", async () => {
    let answer: (v: unknown) => void = () => undefined;
    shell = new FakeShell({ overview: () => new Promise((done) => { answer = done; }) });
    shell.install();
    vi.resetModules();
    await import("../views/email.ts");
    shell.init("shell.tab", {});
    await vi.waitFor(() => expect(shell.one("ui-empty").props.title).toBe("Reading the mailboxes…"));
    expect(shell.one("ui-spinner").props.label).toBe("Reading the mailboxes…");
    answer(OVERVIEW);
    await shell.settle();
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(rows()).toHaveLength(3);
  });

  it("tells a failed first read in a toast with Retry, and shows the mailboxes as not loaded", async () => {
    let fail = true;
    await start({ overview: () => { if (fail) throw new Error("Papote is stopping"); return OVERVIEW; } });
    expect(toasts()).toEqual([{ t: "toast", id: "email-mailboxes", text: "Could not read the mailboxes: Papote is stopping", tone: "danger", action: { label: "Retry" }, cause: "Papote is stopping" }]);
    expect(shell.one("ui-empty").props.title).toBe("Mailboxes not loaded");
    expect(reds()).toEqual([]);
    fail = false;
    shell.post({ t: "toast-action", id: "email-mailboxes" });
    await shell.settle();
    expect(rows()).toHaveLength(3);
  });

  it("keeps the mailboxes shown when a refresh fails, and tells an answer that is not an overview", async () => {
    let answer: unknown = OVERVIEW;
    await start({ overview: () => answer });
    answer = { nope: true };
    await press("refresh");
    expect(toasts().map((t) => t.text)).toEqual(["Could not read the mailboxes: the plugin's backend answered something else"]);
    expect(rows()).toHaveLength(3);
    // The same failure again, read by itself, is not told twice; asked by the person, it is.
    shell.viewEvent("changed");
    await shell.settle();
    expect(toasts()).toHaveLength(1);
    await press("refresh");
    expect(toasts()).toHaveLength(2);
  });

  it("reads again on Refresh and when the backend says something changed", async () => {
    let n = 0;
    await start({ overview: () => (++n === 1 ? { accounts: [] } : OVERVIEW) });
    await press("refresh");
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
