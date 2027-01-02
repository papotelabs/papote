// The address bar and the tab's title against what the tab shows (QA round 2): after Stop the bar
// shows the page on screen; a load that lands where it began gives the bar back to the page; a tab
// whose load failed is titled by its host, never by the engine's error page.

import { describe, expect, it, vi } from "vitest";
import { backend, field, hasButton, lifecycle, person, settled, shell, slowCalls, start, submitSlow, tabByLabel, type World } from "./harness.ts";

lifecycle();

describe("Stop on a tab that has a page", () => {
  it("shows the page's address in the bar, as Reload reloads it (f_01MB9QXARKWNVRD91C5SH7AVZ9)", async () => {
    const slow = slowCalls();
    const w: World = { tabs: [person(1, { url: "https://httpbin.org/delay/8", title: "" })], active: "t1" };
    await start(backend(w, { "page.open": slow.handler }));
    await submitSlow("https://httpbin.org/delay/10");
    // The open is held: wait for what Stop draws, not for the shell to settle.
    shell.event(shell.one("ui-icon-button", { label: "Stop" }), "press");
    await vi.waitFor(() => { expect(hasButton("Reload")).toBe(true); }); // Stop turned back into Reload
    expect(field().props.value).toBe("https://httpbin.org/delay/8");
  });
});

describe("a load that lands on the page it began at", () => {
  it("gives the bar the page's real address once it ended (f_01MB9R4CX1P4H8NFDD179PS5GJ)", async () => {
    vi.useFakeTimers();
    const w: World = { tabs: [person(1, { url: "https://example.com/", title: "Example Domain" })], active: "t1" };
    await start(backend(w));
    shell.event(field(), "input", { value: "http://example.com", seq: 1 });
    shell.event(field(), "submit", { value: "http://example.com" });
    await settled();
    await vi.advanceTimersByTimeAsync(3000);
    await settled();
    expect(field().props.value).toBe("https://example.com/");
  });
});

describe("a tab whose certificate check failed", () => {
  it("is titled by its host, not the engine's \"Privacy error\" (f_01MB9RATX3DWFBJF6KTR6R0WK6)", async () => {
    await start(backend({ tabs: [person(1, { url: "https://expired.badssl.com/", title: "Privacy error", loadError: "net::ERR_CERT_DATE_INVALID" })], active: "t1" }));
    expect(tabByLabel("expired.badssl.com").props.current).toBe(true);
  });
});
