// "Show its worktree in the tabs" (state/conversationWorktree.ts) over a fake window: it sets or
// removes `wt` and nothing else, on a bare workspace address too, keeping the message fragment.

import { describe, expect, it, vi } from "vitest";

const page = vi.hoisted(() => {
  const location = { pathname: "/w/dev/files", search: "?c=c_1&wt=feature", hash: "" };
  const move = (url: string) => {
    const u = new URL(url, "https://papote.invalid");
    Object.assign(location, { pathname: u.pathname, search: u.search, hash: u.hash });
  };
  const history = {
    state: null as unknown,
    pushState: (state: unknown, _title: string, url?: string) => {
      history.state = state;
      if (url !== undefined) move(url);
    },
    replaceState: (state: unknown, _title: string, url?: string) => {
      history.state = state;
      if (url !== undefined) move(url);
    },
    back: () => undefined,
    forward: () => undefined,
  };
  return { location, history, move };
});

vi.stubGlobal("window", {
  location: new Proxy(page.location, { get: (t, k) => (k === "href" ? `https://papote.invalid${t.pathname}${t.search}${t.hash}` : t[k as keyof typeof t]) }),
  history: page.history,
  addEventListener: () => undefined,
});
const router = await import("../src/state/router");
const { showWorktreeInTabs } = await import("../src/state/conversationWorktree");

const at = () => page.location.pathname + page.location.search + page.location.hash;
const go = (url: string) => {
  router.navigate(url, { exact: true });
};

describe("showWorktreeInTabs", () => {
  it("changes only wt in the workspace's panel, keeping the tab, the query and the message fragment", () => {
    go("/w/dev/files/src?c=c_1&wt=feature#m_123");
    showWorktreeInTabs("dev", "c_1", null);
    expect(at()).toBe("/w/dev/files/src?c=c_1#m_123");
    showWorktreeInTabs("dev", "c_1", "other-wt");
    expect(at()).toBe("/w/dev/files/src?c=c_1&wt=other-wt#m_123");
  });

  it("takes wt off a bare workspace address, which keepTab would put back", () => {
    go("/w/dev?c=c_1&wt=feature");
    showWorktreeInTabs("dev", "c_1", null);
    expect(at()).toBe("/w/dev?c=c_1");
    showWorktreeInTabs("dev", "c_1", "feature");
    expect(at()).toBe("/w/dev?c=c_1&wt=feature");
  });

  it("goes to the conversation's workspace from Home or another workspace", () => {
    go("/conversations?c=c_1");
    showWorktreeInTabs("dev", "c_1", "feature");
    expect(at()).toBe("/w/dev?c=c_1&wt=feature");
    go("/w/other/files?c=c_9");
    showWorktreeInTabs("dev", "c_1", "feature");
    expect(at()).toBe("/w/dev?c=c_1&wt=feature");
  });
});
