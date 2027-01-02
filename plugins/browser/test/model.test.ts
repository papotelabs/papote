// The Browser tab's state (views/model.ts): the bar follows the page unless the person types.

import { describe, expect, it } from "vitest";
import { failed, finished, hostOf, initial, linkAsk, messageOf, moved, offered, pageTitle, started, stopped, typed } from "../views/model.ts";

const AT = (url: string, back = false) => ({ url, title: "", canGoBack: back, canGoForward: false });

describe("the address bar", () => {
  it("follows the page while the person is not typing", () => {
    const s = moved(initial(), AT("http://localhost:5173/"));
    expect(s.address).toBe("http://localhost:5173/");
  });

  it("keeps what the person types when the page moves", () => {
    const s = moved(typed(initial(), "docs.r"), AT("http://localhost:5173/a"));
    expect(s.address).toBe("docs.r");
    expect(s.editing).toBe(true);
  });

  it("holds the address submitted while it loads, then follows again", () => {
    const loading = moved(finished(started(typed(initial(), "docs.rs"), "https://docs.rs/")), AT("about:blank"));
    expect(loading).toMatchObject({ address: "https://docs.rs/", editing: false, opening: "https://docs.rs/" });
    const s = moved({ ...loading, opening: null }, AT("https://docs.rs/x", true));
    expect(s.address).toBe("https://docs.rs/x");
    expect(s.history?.canGoBack).toBe(true);
    // Any other call (Back, Reload) drops the address held.
    expect(started(loading).opening).toBeNull();
  });

  it("keeps a failure until the page moves", () => {
    const failed = finished(started(initial()), "refused");
    expect(failed).toMatchObject({ busy: false, error: "refused" });
    expect(moved(failed, AT("http://x/")).error).toBeNull();
  });

  it("names the page by its title, else its address", () => {
    expect(pageTitle(null)).toBe("");
    expect(pageTitle({ ...AT("http://x/"), title: "  " })).toBe("http://x/");
    expect(pageTitle({ ...AT("http://x/"), title: "Docs" })).toBe("Docs");
    expect(messageOf({ message: "no page" })).toBe("no page");
    expect(messageOf(3)).toBe("3");
  });
});

describe("an address's host", () => {
  it("is the address's host, or the text itself when it is no URL", () => {
    expect(hostOf("http://localhost:5173/app")).toBe("localhost:5173");
    expect(hostOf("not a url")).toBe("not a url");
  });
});

describe("what a browser: link asks of the tab", () => {
  it("opens an http(s) address in the person's page", () => {
    expect(linkAsk({ open: "http://localhost:1430/w/dev/files?x=1" })).toEqual({ kind: "open", url: "http://localhost:1430/w/dev/files?x=1" });
    expect(linkAsk({ open: "HTTPS://docs.rs/" })).toEqual({ kind: "open", url: "HTTPS://docs.rs/" });
  });

  it("watches a conversation's page", () => {
    expect(linkAsk({ agent: "c_abc-1" })).toEqual({ kind: "agent", conversation: "c_abc-1" });
  });

  it("asks nothing for another scheme or a malformed value", () => {
    for (const open of ["file:///C:/x", "javascript:alert(1)", "http://a b/", "", "ftp://h/"]) expect(linkAsk({ open })).toBeNull();
    expect(linkAsk({ agent: "../x" })).toBeNull();
    expect(linkAsk({})).toBeNull();
  });
});

describe("failures that are not the call's", () => {
  it("are shown without ending the call that runs", () => {
    const running = started(initial());
    const s = failed(running, "The agents' pages could not be listed: no pages");
    expect(s.busy).toBe(true);
    expect(s.error).toContain("could not be listed");
    expect(failed(s, null).error).toBeNull();
    expect(finished(s).busy).toBe(false);
  });
});

// QA f_01MB9QXARKWNVRD91C5SH7AVZ9: the bar, the page and Reload agree after Stop.
describe("Stop", () => {
  const on8 = moved(initial(), AT("https://httpbin.org/delay/8"));

  it("shows the address of the page on screen, not the one stopped", () => {
    const s = stopped(started(on8, "https://httpbin.org/delay/10", "https://httpbin.org/delay/8"), "https://httpbin.org/delay/8");
    expect(s).toMatchObject({ busy: false, opening: null, editing: false, address: "https://httpbin.org/delay/8" });
  });

  it("keeps the address asked for when nothing was loaded in the tab yet, to edit or open again", () => {
    const s = stopped(started(initial(), "https://httpbin.org/delay/10", "about:blank"), "about:blank");
    expect(s).toMatchObject({ busy: false, opening: null, editing: true, address: "https://httpbin.org/delay/10" });
  });

  it("keeps what the person is typing", () => {
    const s = stopped({ ...started(on8), ...typed(on8, "draft"), busy: true }, "https://httpbin.org/delay/8");
    expect(s).toMatchObject({ busy: false, editing: true, address: "draft" });
  });
});

describe("an address a link asks for", () => {
  it("waits in the bar, kept while the page moves, until a call starts", () => {
    const s = offered(initial(), "http://localhost:8080/admin?x=1");
    expect(s.asked).toBe("http://localhost:8080/admin?x=1");
    expect(moved(s, AT("http://elsewhere/")).address).toBe("http://localhost:8080/admin?x=1");
    expect(started(s, "http://localhost:8080/admin?x=1").asked).toBeNull();
  });

  // Review L5: the warning goes with the link's text, not with the calls made around it.
  it("drops its warning once the person replaces the text, and keeps it while the text is back to the link's", () => {
    const s = offered(initial(), "http://localhost:8080/admin");
    const mine = typed(s, "docs.rs");
    expect(mine.asked).toBeNull();
    expect(typed(s, "http://localhost:8080/admin").asked).toBe("http://localhost:8080/admin");
  });

  it("keeps its warning on Back or Reload while the link's address is still in the bar", () => {
    const s = offered(initial(), "http://localhost:8080/admin");
    const back = started(s);
    expect(back.address).toBe("http://localhost:8080/admin");
    expect(back.asked).toBe("http://localhost:8080/admin");
    expect(finished(back).asked).toBe("http://localhost:8080/admin");
    // Typed over, then Back: no warning for the person's own text.
    expect(started(typed(s, "docs.rs")).asked).toBeNull();
  });
});
