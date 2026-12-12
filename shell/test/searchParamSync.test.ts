// The Marketplace search field kept in step with `?q=` (state/searchParamSync.ts): typing reaches
// the address after a pause, in one write; a commit writes at once, and only when a write waits;
// Back (the address changing) sets the field and drops a write still waiting; the address echoing
// our own write leaves the field as typed (a trailing space kept); a Clear writes at once.

import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createSearchParamSync, type SearchParamSync } from "../src/state/searchParamSync";
import { queryParamOf } from "../src/state/query";

const DEBOUNCE = 300;

let dispose: (() => void) | undefined;
beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
});

/** A sync over a fake address whose writes land in `?q=`, as the router's would. */
function make(first: string | null) {
  const [param, setParam] = createSignal<string | null>(first);
  const write = vi.fn((text: string) => { setParam(queryParamOf(text)); });
  const sync = createRoot((d) => {
    dispose = d;
    return createSearchParamSync({ param, write, debounceMs: DEBOUNCE });
  });
  return { sync, write, setParam };
}

const typeAll = (sync: SearchParamSync, text: string) => {
  for (let i = 1; i <= text.length; i += 1) sync.type(text.slice(0, i));
};

describe("a search field kept in step with ?q=", () => {
  it("starts from the address", () => {
    expect(make("docker").sync.query()).toBe("docker");
    expect(make(null).sync.query()).toBe("");
  });

  it("writes once typing pauses", () => {
    const { sync, write } = make(null);
    typeAll(sync, "git");
    expect(write).not.toHaveBeenCalled();
    vi.advanceTimersByTime(DEBOUNCE);
    expect(write.mock.calls).toEqual([["git"]]);
    expect(sync.carried()).toBe("git");
  });

  it("writes at once on commit, and not again after the pause", () => {
    const { sync, write } = make(null);
    typeAll(sync, "jira");
    sync.commit();
    expect(write.mock.calls).toEqual([["jira"]]);
    vi.advanceTimersByTime(DEBOUNCE);
    sync.commit();
    expect(write).toHaveBeenCalledTimes(1);
  });

  it("takes Back's address and drops the write still waiting", () => {
    const { sync, write, setParam } = make("git");
    typeAll(sync, "dock");
    setParam("rust");
    expect(sync.query()).toBe("rust");
    vi.advanceTimersByTime(DEBOUNCE);
    expect(write).not.toHaveBeenCalled();
  });

  it("keeps a trailing space when its own write comes back", () => {
    const { sync } = make(null);
    sync.type("foo ");
    vi.advanceTimersByTime(DEBOUNCE);
    expect(sync.query()).toBe("foo ");
  });

  it("clears the field and the address at once", () => {
    const { sync, write } = make("git");
    sync.set("");
    expect(sync.query()).toBe("");
    expect(write.mock.calls).toEqual([[""]]);
  });
});
