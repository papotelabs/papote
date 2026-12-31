// What the Browser tab draws in place of a page, against a stand-in shell and a fake backend: the
// new-tab page (its recent sites, the one address bar and its focus) and the plugin's own page for
// a load that failed, on the engine's error page or refused before the page moved.

import { describe, expect, it, vi } from "vitest";
import { agentPage, at, backend, button, calls, field, lifecycle, note, opened, page, person, send, settled, shell, start, strip, type World } from "./harness.ts";

lifecycle();

const world = (over: Partial<World> = {}): World => ({ tabs: [person(1), person(2)], active: "t1", ...over });
const blank = () => person(1, { url: "about:blank", title: "" });
const REFUSED = "net::ERR_CONNECTION_REFUSED";
const retries = () => shell.all("ui-button").filter((b) => shell.text(b) === "Retry");

describe("the new-tab page", () => {
  it("shows when the tab has no address, with the recent sites, and opens one in that tab", async () => {
    await start(backend(world({ tabs: [blank(), person(2)] })));
    expect(shell.all("ui-browser")).toEqual([]);
    // A `ui-empty` under the strip: the shell lays the view out edge to edge, as a loaded page.
    expect(shell.one("ui-empty").props).toMatchObject({ title: "New tab", icon: "globe", text: "Type an address in the bar above, or choose a recent site." });
    expect(shell.text()).toContain("Agents' pages are always open as tabs");
    const chip = shell.one("ui-chip");
    expect(chip.props.label).toBe("localhost:5172");
    await send(chip, "press");
    expect(calls("page.open")).toEqual([{ url: "http://localhost:5172/", tab: "t1" }]);
  });

  it("offers the address once, in the toolbar's bar, which takes the focus when a new tab is shown and not on a poll", async () => {
    await start(backend(world({ tabs: [blank(), person(2)] })));
    expect(shell.all("ui-text-field")).toHaveLength(1);
    const first = field();
    expect(first.props.autoFocus).toBe(true);
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(field().id).toBe(first.id);
    await send(strip(), "select", { key: "t2" });
    expect(field().id).toBe(first.id);
    await send(strip(), "select", { key: "t1" });
    expect(field().id).not.toBe(first.id);
    await send(field(), "submit", { value: " docs.rs " });
    expect(opened()).toEqual(["docs.rs"]);
  });

  it("removes a recent site for good, even with a tab open on it", async () => {
    await start(backend(world({ tabs: [blank(), person(2), person(3)] })));
    const sites = () => shell.all("ui-chip").map((c) => c.props.label);
    expect(sites()).toEqual(["localhost:5173", "localhost:5172"]);
    await send(shell.one("ui-icon-button", { label: "Remove localhost:5173" }), "press");
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(sites()).toEqual(["localhost:5172"]);
    await send(shell.one("ui-icon-button", { label: "Remove localhost:5172" }), "press");
    expect(shell.one("ui-empty").props.text).toBe("Type an address in the bar above. The sites you open appear here.");
  });
});

describe("a page that did not load", () => {
  it("is the plugin's own page, in plain words, with the toolbar alive; Retry reloads and the page returns by itself", async () => {
    vi.useFakeTimers();
    const w = world({ tabs: [person(1, { url: "http://127.0.0.1:59999/", title: "", loadError: REFUSED }), person(2)] });
    await start(backend(w, { "page.history": () => at("http://127.0.0.1:59999/", { canGoBack: true }) }));
    expect(shell.all("ui-browser")).toEqual([]);
    const drawn = shell.one("ui-empty");
    expect(drawn.props).toMatchObject({ title: "This page did not load", icon: "triangle-alert", text: "127.0.0.1:59999 refused the connection. Check that its server is running." });
    expect(shell.text(drawn)).toContain(`Error code: ${REFUSED}`);
    expect(note()).toBe("");
    // No stream says `live` here: Reload works at once, Back once the history is read, and the bar takes a new address.
    expect(button("Reload").disabled).toBe(false);
    expect(field().props.disabled).toBe(false);
    await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => { expect(button("Back").disabled).toBe(false); });
    await send(retries()[0] ?? drawn, "press");
    expect(calls("page.navigate")).toEqual([{ action: "reload", tab: "t1" }]);
    w.tabs = [person(1), person(2)];
    await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => { expect(page().props.page).toEqual({ tab: 1 }); });
    expect(shell.all("ui-empty")).toEqual([]);
  });

  it("is drawn on an agent's tab too, without Retry: the person does not drive it", async () => {
    const agent = agentPage("c_abc123def", { url: "https://down.test/x", loadError: "net::ERR_NAME_NOT_RESOLVED" });
    await start(backend(world({ tabs: [person(1), agent] })));
    await send(strip(), "select", { key: agent.id });
    expect(shell.one("ui-empty").props.text).toBe("No site answers at down.test. Check the address for a typing mistake.");
    expect(retries()).toEqual([]);
  });

  it("says Papote blocked a host an agent's page may not open, and links to the setting that allows it", async () => {
    const agent = agentPage("c_abc123def", { url: "https://elsewhere.test/", loadError: "net::ERR_BLOCKED_BY_CLIENT" });
    await start(backend(world({ tabs: [person(1), agent] })));
    await send(strip(), "select", { key: agent.id });
    const drawn = shell.one("ui-empty");
    expect(String(drawn.props.text)).toMatch(/^Papote blocked elsewhere\.test: an agent's page opens only local addresses and the hosts listed in the Browser plugin's setting “Other hosts agents may open”/);
    expect(shell.byText("ui-link", "Open the Browser plugin's settings").props.href).toBe("papote:settings/plugins/plugin/browser");
    expect(retries()).toEqual([]);
  });

  it("is the same page for an address refused before the page moved, and its Retry opens that address again", async () => {
    let refuse = true;
    const w = world({ tabs: [blank()] });
    // Once allowed, the open lands the page at its address, as the core's does.
    const open = (a: Record<string, unknown>) => { if (refuse) throw new Error("could not open http://127.0.0.1:9/: net::ERR_UNSAFE_PORT"); Object.assign(w.tabs[0] ?? {}, { url: String(a.url) }); return {}; };
    await start(backend(w, { "page.open": open }));
    await send(field(), "submit", { value: "http://127.0.0.1:9/" });
    expect(note()).toBe("");
    expect(shell.one("ui-empty").props.title).toBe("This page did not load");
    expect(String(shell.one("ui-empty").props.text)).toContain("127.0.0.1:9 uses a port that browsers do not open");
    refuse = false;
    await send(retries()[0] ?? strip(), "press");
    expect(opened()).toEqual(["http://127.0.0.1:9/", "http://127.0.0.1:9/"]);
    expect(shell.all("ui-empty")).toEqual([]);
    expect(page().props.page).toEqual({ tab: 1 });
  });

  it("raises no notice when the history cannot be read while the engine swaps to its error page after an open", async () => {
    const w = world({ tabs: [blank()] });
    await start(backend(w, {
      "page.open": () => { w.tabs = [person(1, { url: "chrome-error://chromewebdata/", title: "", loadError: REFUSED })]; return {}; },
      "page.history": () => { throw new Error("Page.getNavigationHistory: Not attached to an active page"); },
    }));
    await send(field(), "input", { value: "http://127.0.0.1:59999/" });
    await send(field(), "submit", { value: "http://127.0.0.1:59999/" });
    expect(calls("page.history")).not.toEqual([]);
    expect(note()).toBe("");
    expect(shell.one("ui-empty").props.text).toBe("127.0.0.1:59999 refused the connection. Check that its server is running.");
  });

  it("shows the newest failure: a refusal over an older error page, then the engine's newer error page at the address asked", async () => {
    vi.useFakeTimers();
    const errorPage = (loadError: string) => [person(1, { url: "chrome-error://chromewebdata/", title: "", loadError })];
    const w = world({ tabs: errorPage(REFUSED) });
    const refusal = (url: string, code: string) => { throw new Error(`could not open ${url}: ${code}`); };
    await start(backend(w, {
      "page.open": (a) => {
        if (a.url === "https://down.test/") w.tabs = errorPage("net::ERR_NAME_NOT_RESOLVED");
        return refusal(String(a.url), a.url === "https://down.test/" ? "net::ERR_NAME_NOT_RESOLVED" : "net::ERR_UNSAFE_PORT");
      },
    }));
    const submit = async (url: string) => { await send(field(), "input", { value: url }); await send(field(), "submit", { value: url }); };
    await submit("http://127.0.0.1:9/");
    await vi.advanceTimersByTimeAsync(1000); // a poll reads the same old error page: the refusal stands over it
    expect(note()).toBe("");
    expect(String(shell.one("ui-empty").props.text)).toContain("127.0.0.1:9 uses a port that browsers do not open");
    await submit("https://down.test/");
    await vi.advanceTimersByTimeAsync(1000); // the engine committed its own error page for it
    await vi.waitFor(() => { expect(shell.one("ui-empty").props.text).toBe("No site answers at down.test. Check the address for a typing mistake."); });
    expect(field().props.value).toBe("https://down.test/");
    await send(retries()[0] ?? strip(), "press");
    expect(calls("page.navigate")).toEqual([{ action: "reload", tab: "t1" }]);
  });
});
