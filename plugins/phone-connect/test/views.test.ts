// The tab (views/tab.ts) and the Dashboard panel (views/panel.ts) against a stand-in shell that
// answers the `papote:phone.*` host calls: unavailable (the flag, another reason), LAN off and on,
// a remote backend, a read that fails, the switch, and that the access key is never written as text.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadViews.ts";

// Joined at run time, so no literal shaped like a key sits in the file for a secret scanner.
const KEY = ["0123", "4567", "89ab", "cdef"].join("").repeat(4);
const ORIGIN = "https://192.168.1.20:8443";
const FINGERPRINT = "AB:CD:EF:01:23:45";

const lan = (over: Record<string, unknown> = {}) => ({
  available: true, mode: "lan", enabled: true, url: `${ORIGIN}/#key=${KEY}`, fingerprint: FINGERPRINT, addresses: ["192.168.1.20", "10.0.0.4"], ...over,
});
const lanOff = () => ({ available: true, mode: "lan", enabled: false });
const remote = () => ({ available: true, mode: "remote", enabled: true, url: `https://papote.example.com/#key=${KEY}` });
const flagOff = () => ({ available: false, mode: "lan", enabled: false, reason: "Remote backend is off in Settings › Experimental." });

let shell: FakeShell;
/** What `phone.pairing` answers now; `enable` and `disable` change it. */
let current: unknown;
let failing: string | null;

async function start(slot: "tab" | "panel", first: unknown, size = "regular"): Promise<void> {
  current = first;
  failing = null;
  const answer = (): unknown => {
    if (failing !== null) throw new Error(failing);
    return current;
  };
  shell = new FakeShell({
    "papote:phone.pairing": answer,
    "papote:phone.enable": () => answer() && (current = lan()),
    "papote:phone.disable": () => answer() && (current = lanOff()),
  });
  shell.install();
  vi.resetModules();
  await import(slot === "tab" ? "../views/tab.ts" : "../views/panel.ts");
  shell.init(slot === "tab" ? "shell.tab" : "dashboard.panel", size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Every string the view wrote: the texts and the string props. The QR's picture is a prop too, checked apart. */
function written(): string[] {
  return [...shell.nodes.values()].flatMap((n: Node) => (n.kind === "text" ? [n.data] : Object.entries(n.props).filter(([k, v]) => typeof v === "string" && k !== "svg").map(([, v]) => v as string)));
}

/** Everything the view says: its texts, and the words in its props (titles, labels). */
const shown = (): string => written().join("\n");

const press = async (node: Node, name: string, payload?: unknown): Promise<void> => {
  shell.event(node, name, payload);
  await shell.settle();
};

describe("the tab", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("says it is reading until the first answer", async () => {
    current = lanOff();
    shell = new FakeShell({ "papote:phone.pairing": () => new Promise(() => undefined) });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init("shell.tab");
    await new Promise((r) => setTimeout(r, 20));
    expect(shown()).toContain("Reading the phone access");
    expect(shell.all("ui-svg")).toEqual([]);
  });

  it("gives the reason, and a link to Settings, when the Remote backend flag is off", async () => {
    await start("tab", flagOff());
    expect(shown()).toContain("Remote backend is off in Settings › Experimental.");
    expect(shown()).toContain("Phone access is not available");
    const link = shell.one("ui-link");
    expect(link.props.href).toBe("papote:settings/experimental/features");
    expect(shell.all("ui-svg")).toEqual([]);
    expect(shell.all("ui-switch")).toEqual([]);
  });

  it("gives another reason as it is, with no link", async () => {
    await start("tab", { available: false, mode: "remote", enabled: false, reason: "The server is read-only." });
    expect(shown()).toContain("The server is read-only.");
    expect(shell.all("ui-link")).toEqual([]);
  });

  it("says so when the server gives no reason", async () => {
    await start("tab", { available: false, mode: "lan", enabled: false });
    expect(shown()).toContain("This server cannot offer phone access.");
  });

  it("shows the switch off, and no code, while the LAN listener is off", async () => {
    await start("tab", lanOff());
    expect(shell.one("ui-switch").props).toMatchObject({ checked: false, disabled: false, label: "Let a phone on this network connect" });
    expect(shell.all("ui-svg")).toEqual([]);
    expect(shown()).toContain("same network");
  });

  it("turns the LAN listener on with the switch, then draws the code, the addresses, the fingerprint and the warnings", async () => {
    await start("tab", lanOff());
    await press(shell.one("ui-switch"), "change", { checked: true });
    expect(shell.calls.map((c) => c.handler)).toEqual(["papote:phone.pairing", "papote:phone.enable"]);
    expect(shell.one("ui-switch").props.checked).toBe(true);
    const svg = shell.one("ui-svg");
    expect(String(svg.props.svg)).toMatch(/^<svg /);
    expect(svg.props).toMatchObject({ label: "QR code that opens Papote on a phone, signed in", zoom: false });
    const text = shown();
    expect(text).toContain("192.168.1.20");
    expect(text).toContain("10.0.0.4");
    expect(text).toContain(FINGERPRINT);
    expect(text).toContain("The code holds your access key");
    expect(text).toContain("Expect a certificate warning, once");
    expect(text).toContain("same network");
    expect(shell.toasts().map((t) => t.text)).toEqual(["Phone access is on."]);
  });

  it("draws the code about 240 px wide, and the fingerprint on short lines of whole pairs", async () => {
    const long = Array.from({ length: 32 }, (_, i) => i.toString(16).padStart(2, "0").toUpperCase()).join(":");
    await start("tab", lan({ fingerprint: long }));
    const side = Number(/width="(\d+)"/.exec(String(shell.one("ui-svg").props.svg))?.[1]);
    expect(side).toBeGreaterThan(200);
    expect(side).toBeLessThanOrEqual(240);
    const lines = shell.all("ui-code").map((n) => n.children.map((id) => shell.nodes.get(id)).map((c) => (c?.kind === "text" ? c.data : "")).join("")).filter((t) => /^[0-9A-F]{2}(:[0-9A-F]{2})+$/.test(t));
    expect(lines).toHaveLength(4);
    expect(lines.every((t) => t.length <= 23)).toBe(true);
    expect(lines.join(":")).toBe(long);
  });

  it("shows the origin alone when the listener has one address", async () => {
    await start("tab", lan({ addresses: [] }));
    expect(shown()).toContain(ORIGIN);
  });

  it("turns it off again", async () => {
    await start("tab", lan());
    await press(shell.one("ui-switch"), "change", { checked: false });
    expect(shell.calls.at(-1)?.handler).toBe("papote:phone.disable");
    expect(shell.all("ui-svg")).toEqual([]);
    expect(shell.toasts().map((t) => t.text)).toEqual(["Phone access is off."]);
  });

  it("tells a change that failed in a toast and keeps what it showed", async () => {
    await start("tab", lanOff());
    failing = "the listener could not bind";
    await press(shell.one("ui-switch"), "change", { checked: true });
    expect(shell.toasts().map((t) => [t.tone, t.text])).toEqual([["danger", "Could not change the phone access: the listener could not bind"]]);
    expect(shell.one("ui-switch").props).toMatchObject({ checked: false, disabled: false });
  });

  it("shows the code and the address of a remote backend, with no switch and no certificate note", async () => {
    await start("tab", remote());
    expect(shell.all("ui-svg")).toHaveLength(1);
    expect(shell.all("ui-switch")).toEqual([]);
    expect(shown()).toContain("https://papote.example.com");
    expect(shown()).toContain("The code holds your access key");
    expect(shown()).not.toContain("certificate");
  });

  it("says there is no address yet for a remote backend that gave none", async () => {
    await start("tab", { available: true, mode: "remote", enabled: true });
    expect(shown()).toContain("The server gave no address yet.");
  });

  it("says so when the address is too long for a code", async () => {
    await start("tab", remote());
    current = { available: true, mode: "remote", enabled: true, url: `https://${"a".repeat(300)}.example.com/#key=${KEY}` };
    await vi.advanceTimersByTimeAsync(5000);
    await shell.settle();
    expect(shell.all("ui-svg")).toEqual([]);
    expect(shown()).toContain("The server gave no address yet.");
  });

  it("never writes the access key as text, a label or any prop", async () => {
    for (const first of [lan(), remote()]) {
      await start("tab", first);
      expect(written().join("\n")).not.toContain(KEY);
      expect(written().join("\n")).not.toContain("#key");
      expect(String(shell.one("ui-svg").props.svg)).not.toContain(KEY);
    }
  });

  it("offers Retry when the first read fails, and draws the pairing once it works", async () => {
    await start("tab", lanOff());
    shell = new FakeShell({ "papote:phone.pairing": () => { throw new Error("refused"); } });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init("shell.tab");
    await shell.settle();
    expect(shown()).toContain("Phone access not loaded");
    expect(shown()).toContain("Could not read the phone access: refused");
    shell.handlers["papote:phone.pairing"] = () => lanOff();
    await press(shell.byText("ui-button", "Retry"), "press");
    expect(shell.all("ui-switch")).toHaveLength(1);
  });

  it("does not take an answer it cannot read for the pairing", async () => {
    await start("tab", { nonsense: true });
    expect(shown()).toContain("the server answered something else");
  });

  it("reads again every few seconds while it shows, and keeps what it showed when a read fails", async () => {
    await start("tab", lanOff());
    current = lan();
    await vi.advanceTimersByTimeAsync(5000);
    await shell.settle();
    expect(shell.all("ui-svg")).toHaveLength(1);
    failing = "down";
    await vi.advanceTimersByTimeAsync(5000);
    await shell.settle();
    expect(shell.all("ui-svg")).toHaveLength(1);
    expect(shell.toasts()).toEqual([]);
  });

  it("follows the locale, falling back to English", async () => {
    await start("tab", lanOff());
    shell.init("shell.tab", "regular", "fr");
    await shell.settle();
    expect(shown()).toContain("Phone connect");
    expect(shell.refused).toEqual([]);
  });
});

describe("the panel", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows a small code and its address without the key", async () => {
    await start("panel", lan(), "compact");
    expect(shell.all("ui-svg")).toHaveLength(1);
    // Drawn up to 640 px and fitted to the panel's column: 45 modules with the quiet zone, 14 px each.
    expect(String(shell.one("ui-svg").props.svg)).toContain('width="630" height="630"');
    expect(shown()).toContain(ORIGIN);
    expect(written().join("\n")).not.toContain(KEY);
    expect(shell.all("ui-page-header")).toEqual([]);
  });

  it("opens the tab from its button", async () => {
    await start("panel", lan());
    await press(shell.byText("ui-button", "Open Phone connect"), "press");
    expect(shell.navigations).toEqual(["papote:phone-connect"]);
  });

  it("says it is off, with a way to the tab, while the listener is off", async () => {
    await start("panel", lanOff());
    expect(shown()).toContain("Phone access is off.");
    await press(shell.byText("ui-button", "Open Phone connect"), "press");
    expect(shell.navigations).toEqual(["papote:phone-connect"]);
  });

  it("shows the reason when unavailable, with the link to the flag", async () => {
    await start("panel", flagOff());
    expect(shown()).toContain("Remote backend is off in Settings › Experimental.");
    expect(shell.one("ui-link").props.href).toBe("papote:settings/experimental/features");
  });

  it("shows a remote backend's code", async () => {
    await start("panel", remote());
    expect(shell.all("ui-svg")).toHaveLength(1);
    expect(shown()).toContain("https://papote.example.com");
  });

  it("offers Retry when it cannot read, and follows the locale", async () => {
    shell = new FakeShell({ "papote:phone.pairing": () => { throw new Error("refused"); } });
    shell.install();
    vi.resetModules();
    await import("../views/panel.ts");
    shell.init("dashboard.panel");
    await shell.settle();
    expect(shown()).toContain("Phone access not loaded");
    shell.handlers["papote:phone.pairing"] = () => lanOff();
    shell.init("dashboard.panel", "regular", "fr");
    await shell.settle();
    await press(shell.byText("ui-button", "Retry"), "press");
    expect(shown()).toContain("Phone access is off.");
  });
});
