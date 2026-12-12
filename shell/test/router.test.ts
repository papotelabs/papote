// The router (state/router.ts) over a fake window: `navigate` pushes or replaces an entry, and
// stays put for the address already shown; the `with*` builders write the query as the shell's
// links do (`%20`, never `+`), so the same place never reads as a new one.

import { describe, expect, it, vi } from "vitest";

const page = vi.hoisted(() => {
  const location = { pathname: "/w/dev/files", search: "?q=two%20words&c=c_1", hash: "", href: "" };
  const pushed: string[] = [];
  const replaced: string[] = [];
  const move = (url: string) => {
    const u = new URL(url, "https://papote.invalid");
    Object.assign(location, { pathname: u.pathname, search: u.search, hash: u.hash });
  };
  const history = {
    state: null as unknown,
    pushState: (state: unknown, _title: string, url?: string) => {
      history.state = state;
      if (url !== undefined) { pushed.push(url); move(url); }
    },
    replaceState: (state: unknown, _title: string, url?: string) => {
      history.state = state;
      if (url !== undefined) { replaced.push(url); move(url); }
    },
    back: () => undefined,
    forward: () => undefined,
  };
  return { location, history, pushed, replaced };
});

const { navigate, withConversation, withSearch, currentAddress } = await (async () => {
  vi.stubGlobal("window", {
    location: new Proxy(page.location, { get: (t, k) => (k === "href" ? `https://papote.invalid${t.pathname}${t.search}${t.hash}` : t[k as keyof typeof t]) }),
    history: page.history,
    addEventListener: () => undefined,
  });
  return import("../src/state/router");
})();

describe("router", () => {
  it("writes a space as %20 in withConversation, as the other builders do", () => {
    expect(withConversation(null)).toBe("/w/dev/files?q=two%20words");
    expect(withConversation("c_2")).toBe("/w/dev/files?q=two%20words&c=c_2");
    expect(withSearch("two words")).toBe("/w/dev/files?q=two%20words&c=c_1");
  });

  it("pushes no entry for the address already shown", () => {
    navigate(withConversation("c_1"));
    expect(page.pushed).toEqual([]);
    navigate(withConversation(null));
    expect(page.pushed).toEqual(["/w/dev/files?q=two%20words"]);
    expect(currentAddress()).toBe("/w/dev/files?q=two%20words");
  });

  it("replaces rather than pushes when asked", () => {
    navigate("/w/dev/files?c=c_3", { replace: true });
    expect(page.replaced.at(-1)).toBe("/w/dev/files?c=c_3");
    expect(page.pushed).toHaveLength(1);
  });
});
