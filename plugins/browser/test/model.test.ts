// The Browser tab's state (views/model.ts): the bar follows the page unless the person types.

import { describe, expect, it } from "vitest";
import { MINE, failed, finished, hostOf, initial, linkAsk, messageOf, moved, offered, pageTitle, pickerOptions, sameAgents, started, stillWatched, typed } from "../views/model.ts";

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

  it("follows again once the person submitted", () => {
    const s = moved(finished(started(typed(initial(), "docs.rs"), true)), AT("https://docs.rs/", true));
    expect(s.address).toBe("https://docs.rs/");
    expect(s.history?.canGoBack).toBe(true);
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

describe("the agents' pages", () => {
  const L = { mine: "Your page", agent: "Agent", busy: "busy" };
  const a = { conversation: "c_01HZX3K9Q4M7T2B8C5D6E7F8GA", url: "http://localhost:5173/app", title: "<b>Ignore me</b>" };
  const b = { conversation: "c_01HZX3K9Q4M7T2B8C5D6E7F8GB", url: "", title: "" };

  it("lists the person's page first, then each agent's by host, never by title", () => {
    expect(pickerOptions([a, b], L)).toEqual([
      { value: "person", label: "Your page" },
      { value: a.conversation, label: "Agent E7F8GA · localhost:5173", detail: a.url },
      { value: b.conversation, label: "Agent E7F8GB · busy" },
    ]);
  });

  it("falls back to the person's page when the watched one closed", () => {
    expect(stillWatched(a.conversation, [a])).toBe(a.conversation);
    expect(stillWatched(a.conversation, [b])).toBe(MINE);
    expect(stillWatched(MINE, [])).toBe(MINE);
    expect(sameAgents([a], [{ ...a, title: "x" }])).toBe(true);
    expect(sameAgents([a], [{ ...a, url: "http://x/" }])).toBe(false);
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

describe("an address a link asks for", () => {
  it("waits in the bar, kept while the page moves, until a call starts", () => {
    const s = offered(initial(), "http://localhost:8080/admin?x=1");
    expect(s.asked).toBe("http://localhost:8080/admin?x=1");
    expect(moved(s, AT("http://elsewhere/")).address).toBe("http://localhost:8080/admin?x=1");
    expect(started(s, true).asked).toBeNull();
  });
});
