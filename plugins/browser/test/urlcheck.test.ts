// The Dashboard panel URL check (views/panel/urlcheck.ts) in a stand-in shell, backend and
// dashboard: setting the address and interval into its config, a check's facts and thumbnail, a
// host not allowed, a timeout or failure in the core's words without its method's name, "another
// check runs now" tried again quietly, checks only while shown, Check now, a new address from the
// dashboard, and the layout by the dashboard's columns whatever the size class.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { ConfigHost } from "@papote/plugin-common/testing";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadUrlcheck.ts";

class PanelShell extends FakeShell {
  panel(config: Record<string, unknown>, columns: number, size: string): void {
    this.initView("dashboard.panel", { instance: "p_1", dashboard: "d_1", columns, rows: "fit", config }, size);
  }

  /** The dashboard sends the panel's context again, with `config`. */
  config(config: Record<string, unknown>, columns = 2): void {
    this.sendContext({ instance: "p_1", dashboard: "d_1", columns, rows: "fit", config });
  }

  /** A handler's error reaches the view with its `data`, as the shell sends it. */
  protected override failure(e: unknown): { code: string | number; message: string; data?: unknown } {
    const data = typeof e === "object" && e !== null ? (e as { data?: unknown }).data : undefined;
    return { ...super.failure(e), ...(data === undefined ? {} : { data }) };
  }
}

let shell: PanelShell;
let started: PanelShell[] = [];

// Each panel keeps a timer for its next check until disposed: dispose them, and let it arrive.
afterEach(async () => {
  for (const s of started) s.dispose();
  if (vi.isFakeTimers()) await vi.advanceTimersByTimeAsync(1);
  else await new Promise((r) => setTimeout(r, 0));
  started = [];
  vi.useRealTimers();
});

/** Lets the panel and the stand-in shell finish: the shell's own wait, or turns of a fake clock. */
async function settled(): Promise<void> {
  if (!vi.isFakeTimers()) return shell.settle();
  for (let i = 0; i < 10; i += 1) await vi.advanceTimersByTimeAsync(1);
}

async function open(handlers: Record<string, Handler>, config: Record<string, unknown> = {}, opts: { host?: ConfigHost; columns?: number; size?: string; hidden?: boolean } = {}): Promise<void> {
  shell = new PanelShell(handlers, opts.host);
  started.push(shell);
  shell.install();
  vi.resetModules();
  await import("../views/panel/urlcheck.ts");
  shell.panel(config, opts.columns ?? 2, opts.size ?? "regular");
  if (opts.hidden) shell.shown(false);
  await settled();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await settled();
  expect(shell.refused).toEqual([]);
}

const URL = "http://localhost:5173/";
const answer = (over: Record<string, unknown> = {}) => ({
  url: URL, status: 200, elapsedMs: 412, title: "Home",
  problems: { consoleErrors: 1, exceptions: 0, failedRequests: 2, blockedRequests: 0 },
  thumbnail: { width: 320, height: 200, rev: 1 },
  ...over,
});
const refusal = (kind: string, message: string) => Object.assign(new Error(message), { data: { kind, message } });
const checks = () => shell.calls.filter((c) => c.handler === "url.check").map((c) => c.args.url);
const kv = () => Object.fromEntries(shell.all("ui-kv-item").map((i) => [i.props.label, shell.textOf(i)]));
const button = (label: string): Node => {
  const found = [...shell.all("ui-button", { label }), ...shell.all("ui-icon-button", { label })];
  if (found.length !== 1) throw new Error(`${found.length} buttons ${label}`);
  return found[0] as Node;
};

describe("the URL check panel", () => {
  it("says no URL is set, and sets one with its interval into its config", async () => {
    await open({ "url.check": () => answer() });
    expect(shell.one("ui-empty").props.title).toBe("No URL to check");
    expect(checks()).toEqual([]);
    await act(shell.byText("ui-button", "Set the URL"));
    // Cancel, then the primary Save, at the end of the form.
    const actions = shell.find("ui-row", (r) => r.children.includes(shell.byText("ui-button", "Save").id));
    expect(actions.props.justify).toBe("end");
    expect(actions.children.map((id) => shell.textOf(shell.nodes.get(id) as Node))).toEqual(["Cancel", "Save"]);
    await act(shell.one("ui-text-field"), "input", { value: "ftp://x.test", seq: 1 });
    await act(shell.byText("ui-button", "Save"));
    expect(shell.one("ui-text-field").props.error).toBe("Type an http or https address, without a user or password.");
    expect(shell.configs).toEqual([]);
    await act(shell.one("ui-text-field"), "input", { value: "localhost:5173/", seq: 2 });
    await act(shell.one("ui-number-field"), "change", { value: 0 });
    await act(shell.byText("ui-button", "Save"));
    expect(shell.configs).toEqual([{ url: URL, minutes: 1 }]);
    expect(checks()).toEqual([URL]);
    expect(shell.one("ui-status").props.state).toBe("succeeded");
  });

  it("closes the form on Cancel, and keeps it open with why when the dashboard refuses the save", async () => {
    await open({ "url.check": () => answer() }, {}, { host: () => ({ code: "refused", message: "the dashboard file is read-only" }) });
    await act(shell.byText("ui-button", "Set the URL"));
    await act(shell.one("ui-text-field"), "submit", { value: "docs.rs" });
    expect(shell.configs).toEqual([{ url: "https://docs.rs", minutes: 5 }]);
    expect(shell.text(shell.one("ui-callout"))).toContain("the dashboard file is read-only");
    await act(shell.byText("ui-button", "Cancel"));
    expect(shell.all("ui-text-field")).toEqual([]);
    expect(shell.one("ui-empty").props.title).toBe("No URL to check");
  });

  it("checks the address at once and shows its facts, and a thumbnail that opens it in the Browser tab", async () => {
    await open({ "url.check": () => answer({ url: "http://localhost:5173/login" }) }, { url: URL, minutes: 10 });
    expect(checks()).toEqual([URL]);
    const status = shell.one("ui-status");
    // The code is said once, among the facts, not beside "Up" too.
    expect([status.props.state, status.props.detail, shell.textOf(status)]).toEqual(["succeeded", undefined, "Up"]);
    expect(shell.text()).toContain("Every 10 min");
    expect(kv()).toMatchObject({
      "Status code": "200", "Response time": "412 ms", "Page title": "Home", "Leads to": "http://localhost:5173/login",
      "Problems on the page": "1 error message, 2 files that did not load",
    });
    expect(shell.one("ui-time").props.at).toEqual(expect.any(Number));
    const link = shell.find("ui-link", (l) => l.children.length > 0 && shell.nodes.get(l.children[0] ?? "")?.tag === "ui-image");
    expect(link.props.href).toBe("papote:browser?open=http%3A%2F%2Flocalhost%3A5173%2F");
    expect(shell.one("ui-image").props).toMatchObject({ source: "url.thumbnail", args: { url: URL }, rev: 1, label: `The page at ${URL}: open it in the Browser tab` });
  });

  it("is down from 400, says when there is no status, title or problem, and draws no picture it was not given", async () => {
    let next: Record<string, unknown> = answer({ status: 503, thumbnail: undefined });
    await open({ "url.check": () => next }, { url: URL }, { columns: 1 });
    expect(shell.one("ui-status").props.state).toBe("failed");
    expect(shell.all("ui-image")).toEqual([]);
    next = answer({ status: null, title: " ", problems: { consoleErrors: 0, exceptions: 2, failedRequests: 0, blockedRequests: 1 } });
    await act(button("Check now"));
    expect(shell.one("ui-status").props.state).toBe("warning");
    expect(shell.textOf(shell.one("ui-status"))).toBe("Loaded, no status code");
    expect(kv()).toMatchObject({ "Page title": "(no title)", "Problems on the page": "2 script errors, 1 file from a host not allowed" });
    expect(kv()).not.toHaveProperty("Status code");
    next = answer({ problems: { consoleErrors: 0, exceptions: 0, failedRequests: 0, blockedRequests: 0 } });
    await act(button("Check now"));
    expect(kv()["Problems on the page"]).toBe("None");
    expect(shell.one("ui-image")).toBeTruthy();
  });

  it("says a host is not allowed, and where to allow it", async () => {
    await open({ "url.check": () => { throw refusal("host", "browser.check: example.com is not checked: …"); } }, { url: "https://example.com" });
    const callout = shell.one("ui-callout");
    // It was refused, never checked: no "Last checked".
    expect(callout.props.title).toBe("Not checked: this host is not allowed");
    expect(shell.all("ui-time")).toEqual([]);
    expect(shell.text()).not.toContain("Last checked");
    expect(shell.textOf(callout)).toContain("setting “Other hosts agents may open”");
    expect(callout.props.icon).toBe("shield");
    expect(shell.byText("ui-link", "Open the Browser plugin's settings").props.href).toBe("papote:settings/plugins/plugin/browser");
    expect(shell.all("ui-status")).toEqual([]);
  });

  it("is down with one message in plain words, the address said once and the core's words behind Details", async () => {
    let fail: unknown = refusal("failed", "browser.check: could not open http://127.0.0.1:59999/: net::ERR_CONNECTION_REFUSED");
    await open({ "url.check": () => { if (fail) throw fail; return { nope: true }; } }, { url: "http://127.0.0.1:59999/" });
    expect(shell.one("ui-status").props.state).toBe("failed");
    const callout = () => shell.one("ui-callout");
    expect(callout().props).toMatchObject({ tone: "danger", details: "could not open http://127.0.0.1:59999/: net::ERR_CONNECTION_REFUSED", detailsLabel: "Details" });
    expect(callout().props.title).toBeUndefined();
    expect(shell.all("ui-disclosure")).toEqual([]);
    expect(shell.textOf(callout())).toBe("The connection was refused. Check that the server is running.");
    // The address is shown once, above; the core method's name and the code are only behind Details.
    expect(shell.text().split("127.0.0.1:59999")).toHaveLength(2);
    expect(shell.text()).not.toContain("ERR_");
    expect(shell.text()).not.toContain("browser.check");
    fail = refusal("timeout", "browser.check: http://localhost:5173/ did not answer within 10000 ms");
    await act(button("Check now"));
    expect(shell.textOf(callout())).toBe("It took too long to answer. It may be busy or down: it is checked again at the next interval.");
    fail = refusal("failed", "browser.check: could not open http://127.0.0.1:59999/: the origin rules blocked https://login.example.com/start: not listed");
    await act(button("Check now"));
    expect(shell.textOf(callout())).toContain("The page leads to login.example.com, a host the check may not reach.");
    expect(shell.byText("ui-link", "Open the Browser plugin's settings").props.href).toBe("papote:settings/plugins/plugin/browser");
    expect(callout().props.details).toContain("the origin rules blocked https://login.example.com/start");
    fail = new Error("the browser has stopped");
    await act(button("Check now"));
    expect(callout().props).toMatchObject({ details: "the browser has stopped" });
    expect(shell.textOf(callout())).toBe("The check could not finish.");
    fail = null;
    await act(button("Check now"));
    expect(shell.textOf(callout())).toBe("The check's answer could not be read.");
    expect(callout().props.details).toBeUndefined();
  });

  it("in one column gives the message the callout's full width, the core's words in a fold under it that stays open", async () => {
    let fail: unknown = refusal("failed", "browser.check: could not open http://127.0.0.1:59999/: net::ERR_CONNECTION_REFUSED");
    await open({ "url.check": () => { if (fail) throw fail; return { nope: true }; } }, { url: "http://127.0.0.1:59999/" }, { columns: 1 });
    const callout = shell.one("ui-callout");
    expect(callout.props.details).toBeUndefined();
    expect(shell.textOf(callout)).toBe("The connection was refused. Check that the server is running.");
    const fold = () => shell.one("ui-disclosure");
    expect(fold().props).toEqual({ label: "Details", open: false });
    expect(shell.textOf(fold())).toBe("could not open http://127.0.0.1:59999/: net::ERR_CONNECTION_REFUSED");
    expect(shell.find("ui-code", () => true)).toBeTruthy();
    await act(fold(), "toggle", { open: true });
    fail = refusal("timeout", "browser.check: http://localhost:5173/ did not answer within 10000 ms");
    await act(button("Check now"));
    expect(fold().props.open).toBe(true);
    expect(shell.textOf(fold())).toContain("did not answer within 10000 ms");
    // No words from the core: nothing to fold.
    fail = null;
    await act(button("Check now"));
    expect(shell.all("ui-disclosure")).toEqual([]);
  });

  it("tries again quietly, soon, when another check of the plugin runs", async () => {
    vi.useFakeTimers();
    let busy = true;
    await open({ "url.check": () => { if (busy) throw refusal("busy", "browser.check: another check of this plugin runs now"); return answer(); } }, { url: URL });
    expect(checks()).toEqual([URL]);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.one("ui-spinner").props.label).toBe("Checking for the first time…");
    // Said once, by the spinner: no text beside it repeats it.
    expect(shell.all("ui-text").filter((t) => shell.textOf(t).includes("Checking for the first time"))).toEqual([]);
    busy = false;
    await vi.advanceTimersByTimeAsync(5000);
    await settled();
    expect(checks()).toEqual([URL, URL]);
    expect(shell.one("ui-status").props.state).toBe("succeeded");
    await vi.advanceTimersByTimeAsync(5 * 60_000);
    await settled();
    expect(checks()).toHaveLength(3);
  });

  it("checks only while shown", async () => {
    await open({ "url.check": () => answer() }, { url: URL }, { hidden: true });
    expect(checks()).toEqual([]);
    expect(shell.text()).toContain("Not checked yet: it checks while the panel is shown.");
    shell.shown(true);
    await settled();
    expect(checks()).toEqual([URL]);
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(checks()).toEqual([URL]);
  });

  it("checks a new address from the dashboard at once, dropping the old one's facts", async () => {
    await open({ "url.check": (args) => answer({ url: args.url, title: String(args.url) }) }, { url: URL });
    shell.config({ url: "http://localhost:3000/", minutes: 5 });
    await settled();
    expect(checks()).toEqual([URL, "http://localhost:3000/"]);
    expect(kv()["Page title"]).toBe("http://localhost:3000/");
    shell.config({ url: "http://localhost:3000/", minutes: 30 });
    await settled();
    expect(checks()).toHaveLength(2);
    expect(shell.text()).toContain("Every 30 min");
  });

  it("opens its settings with the address and interval set, and draws Check now as an icon in one column", async () => {
    await open({ "url.check": () => answer() }, { url: URL, minutes: 15 }, { columns: 1 });
    expect(shell.all("ui-icon-button", { label: "Check now" })).toHaveLength(1);
    await act(button("Panel settings"));
    expect(shell.one("ui-text-field").props.value).toBe(URL);
    expect(shell.one("ui-number-field").props.value).toBe(15);
  });

  it("keeps the wide layout from two columns in a compact box, as at Half width, and when the environment changes", async () => {
    await open({ "url.check": () => answer() }, { url: URL }, { size: "compact" });
    const wide = () => {
      expect(shell.all("ui-button", { label: "Check now" })).toHaveLength(1);
      expect(shell.one("ui-kv").props.layout).toBe("inline");
      // The facts and the thumbnail side by side: one row holds both.
      const image = shell.one("ui-image");
      expect(shell.all("ui-row").some((r) => r.children.some((c) => shell.nodes.get(c)?.tag === "ui-stack") && shell.all("ui-link").some((l) => r.children.includes(l.id) && l.children.includes(image.id)))).toBe(true);
    };
    wide();
    shell.post({ t: "init", api: 1, slot: "dashboard.panel", context: {}, theme: { mode: "light", tokens: {} }, locale: "fr", size: "regular" });
    await settled();
    wide();
  });

  it("stacks the facts above the thumbnail in one column", async () => {
    await open({ "url.check": () => answer() }, { url: URL }, { columns: 1, size: "regular" });
    expect(shell.one("ui-kv").props.layout).toBe("stacked");
    expect(shell.all("ui-icon-button", { label: "Check now" })).toHaveLength(1);
  });
});
