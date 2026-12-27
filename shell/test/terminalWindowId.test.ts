// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { windowId } from "../src/terminal/windowId";

describe("the window's id", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    sessionStorage.clear();
  });

  it("is made once and kept for the next read, as a reload keeps it", () => {
    const first = windowId();
    expect(first).toMatch(/^[A-Za-z0-9_-]{1,64}$/);
    expect(windowId()).toBe(first);
    expect(sessionStorage.getItem("papote.terminal.window")).toBe(first);
  });

  it("replaces a stored value the server would refuse", () => {
    sessionStorage.setItem("papote.terminal.window", "not valid!");
    expect(windowId()).toMatch(/^[A-Za-z0-9_-]{1,64}$/);
  });

  it("still gives one id, the same for the page's life, when storage throws", () => {
    vi.stubGlobal("sessionStorage", {
      getItem: () => { throw new Error("denied"); },
      setItem: () => { throw new Error("denied"); },
    });
    const id = windowId();
    expect(id).toMatch(/^[A-Za-z0-9_-]{1,64}$/);
    expect(windowId()).toBe(id);
  });
});
