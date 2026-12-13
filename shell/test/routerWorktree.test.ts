// The shell keys `wt` and `end` in the router (state/router.ts) over a fake window: read from the
// address, kept when the page moves within it, restored by Back and Forward (a `popstate`), and
// `wt` told only to the views of the workspace the page holds.

import { describe, expect, it, vi } from "vitest";

const page = vi.hoisted(() => {
  const location = { pathname: "/w/dev/git", search: "?c=c_1", hash: "", href: "" };
  const listeners: Record<string, ((e: { state: unknown }) => void)[]> = {};
  const entries: string[] = ["/w/dev/git?c=c_1"];
  let at = 0;
  const move = (url: string) => {
    const u = new URL(url, "https://papote.invalid");
    Object.assign(location, { pathname: u.pathname, search: u.search, hash: u.hash });
  };
  const history = {
    state: null as unknown,
    pushState: (state: unknown, _title: string, url?: string) => {
      history.state = state;
      if (url === undefined) return;
      entries.splice(at + 1, entries.length, url);
      at += 1;
      move(url);
    },
    replaceState: (state: unknown, _title: string, url?: string) => {
      history.state = state;
      if (url === undefined) return;
      entries[at] = url;
      move(url);
    },
    back: () => undefined,
    forward: () => undefined,
  };
  /** Back (-1) or Forward (+1) as the browser does it: the address moves, then `popstate`. */
  const go = (step: number) => {
    at += step;
    move(entries[at] ?? "/");
    for (const fn of listeners.popstate ?? []) fn({ state: null });
  };
  const addEventListener = (name: string, fn: (e: { state: unknown }) => void) => {
    (listeners[name] ??= []).push(fn);
  };
  return { location, history, go, addEventListener };
});

const router = await (async () => {
  vi.stubGlobal("window", {
    location: new Proxy(page.location, { get: (t, k) => (k === "href" ? `https://papote.invalid${t.pathname}${t.search}${t.hash}` : t[k as keyof typeof t]) }),
    history: page.history,
    addEventListener: page.addEventListener,
  });
  return import("../src/state/router");
})();
const { navigate, worktreeParam, endParam, viewWorktree, pluginQuery, currentAddress } = router;
const { tabHref } = await import("../src/state/pluginAddress");

describe("the shell keys wt and end in the router", () => {
  it("reads them from the address, and neither is the plugin's", () => {
    expect(worktreeParam()).toBeNull();
    navigate("/w/dev/git?c=c_1&wt=fix-runner&end=merge&sel=a");
    expect(worktreeParam()).toBe("fix-runner");
    expect(endParam()).toBe("merge");
    expect(pluginQuery()).toEqual({ sel: "a" });
  });

  it("ignores a malformed one", () => {
    navigate("/w/dev/git?wt=..%2Fx&end=Merge");
    expect(worktreeParam()).toBeNull();
    expect(endParam()).toBeNull();
  });

  it("keeps them when a tab's view moves its own part of the address", () => {
    navigate("/w/dev/git?c=c_1&wt=fix-runner&end=merge");
    navigate(tabHref("dev", "git", ["log"], { sel: "b" }, window.location.search));
    expect(currentAddress()).toBe("/w/dev/git/log?c=c_1&wt=fix-runner&end=merge&sel=b");
    expect(worktreeParam()).toBe("fix-runner");
    expect(endParam()).toBe("merge");
  });

  it("restores them with Back and Forward", () => {
    navigate("/"); // wt is kept across a workspace's pages: start outside it
    navigate("/w/dev/git?c=c_1");
    navigate("/w/dev/git?c=c_1&wt=one");
    navigate("/w/dev/git?c=c_1&wt=two&end=discard");
    page.go(-1);
    expect(worktreeParam()).toBe("one");
    expect(endParam()).toBeNull();
    page.go(-1);
    expect(worktreeParam()).toBeNull();
    page.go(2);
    expect(worktreeParam()).toBe("two");
    expect(endParam()).toBe("discard");
  });

  it("tells wt only to the views of the workspace the page holds", () => {
    navigate("/w/dev/files?wt=fix");
    expect(viewWorktree("dev")).toBe("fix");
    expect(viewWorktree("other")).toBeNull();
    expect(viewWorktree(null)).toBeNull();
    navigate("/settings/plugins/git?ws=dev&wt=fix");
    expect(viewWorktree("dev")).toBe("fix");
    navigate("/?wt=fix");
    expect(viewWorktree("dev")).toBeNull();
  });
});
