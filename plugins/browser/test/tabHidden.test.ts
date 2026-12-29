// The Browser tab mounted while hidden: its poller must still follow the tabs and the page once it
// is shown (wiki: Browser plugin › The Browser tab: "the bar reads the page's history every second
// while the page is shown"). The SDK says `visible()` is true until the shell says otherwise, so the
// hidden start is made here by standing in for `visible` while the tab starts.

import { describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";

const view = vi.hoisted(() => ({ hiddenAtStart: true }));

vi.mock("@papote/plugin/view", async (original) => {
  const real = await original<typeof import("@papote/plugin/view")>();
  return { ...real, visible: () => (view.hiddenAtStart ? false : real.visible()) };
});

const at = (url: string) => ({ url, title: "", canGoBack: false, canGoForward: false });
const tab = { id: "t1", page: { tab: 1 }, owner: "person", url: "http://a.test/", title: "A", favicon: null, loading: false, active: true, closed: false, shares: [], access: null };

describe("a tab first mounted hidden", () => {
  it("follows the page once it is shown", async () => {
    let url = "http://a.test/";
    const shell = new FakeShell({ "page.tabs": () => ({ tabs: [tab], active: "t1" }), "page.history": () => at(url) });
    shell.install();
    await import("../views/tab.ts");
    shell.init();
    await shell.settle();
    view.hiddenAtStart = false;
    shell.event(shell.one("ui-browser"), "live", { live: true });
    await shell.settle();
    url = "http://a.test/clicked";
    shell.shown(false);
    await shell.settle();
    shell.shown(true);
    await shell.settle();
    expect(shell.one("ui-text-field", { label: "Address" }).props.value).toBe("http://a.test/clicked");
    shell.dispose();
    await shell.settle();
  });
});
