// The record of the person's last open (openRecord.ts): the address as the backend opens it, read
// leniently, and what a view that starts does with it at each tab list.

import { describe, expect, it, vi } from "vitest";
import { OPEN_FRESH_MS, OPEN_KEY, isFresh, openedUrl, readOpen, resumeOf } from "../views/openRecord.ts";
import { backend, field, lifecycle, modelTab, person, send, shell, start, type World } from "./harness.ts";

lifecycle();

describe("openedUrl", () => {
  it("is the address the backend opens, as the engine writes it, without its fragment", () => {
    expect(openedUrl("slow.test/docs")).toBe("https://slow.test/docs");
    expect(openedUrl(" docs.rs ")).toBe("https://docs.rs/");
    expect(openedUrl("localhost:3000/x?next=https://a")).toBe("http://localhost:3000/x?next=https://a");
    expect(openedUrl("127.0.0.1")).toBe("http://127.0.0.1/");
    expect(openedUrl("[::1]:8080")).toBe("http://[::1]:8080/");
    expect(openedUrl("localhost.evil.test")).toBe("https://localhost.evil.test/");
    expect(openedUrl("HTTP://Example.com/a#b")).toBe("http://example.com/a");
  });

  it("is none for an address with a user name or password, one that is no web address, or too long", () => {
    expect(openedUrl("https://user:pw@a.test/")).toBeNull();
    expect(openedUrl("user@a.test")).toBeNull();
    for (const address of ["about:blank", "ftp://a.test/", "javascript:alert(1)", "https://a b/", ""]) expect(openedUrl(address)).toBeNull();
    expect(openedUrl(`https://a.test/${"x".repeat(2000)}`)).toBeNull();
  });
});

describe("readOpen", () => {
  it("reads a record as one is written, and nothing else", () => {
    const r = { tab: "t1", url: "https://a.test/", at: 5 };
    expect(readOpen(r)).toEqual(r);
    for (const v of [null, "x", 3, { ...r, tab: 1 }, { ...r, tab: "a b" }, { ...r, url: "a.test" }, { ...r, url: "https://u:p@a.test/" }, { ...r, at: "5" }, { ...r, at: Number.NaN }]) {
      expect(readOpen(v)).toBeNull();
    }
  });

  it("counts a record fresh for a few seconds, never one from a clock set back", () => {
    const r = { tab: "t1", url: "https://a.test/", at: 1000 };
    expect(isFresh(r, 1000 + OPEN_FRESH_MS)).toBe(true);
    expect(isFresh(r, 1001 + OPEN_FRESH_MS)).toBe(false);
    expect(isFresh(r, 999)).toBe(false);
  });
});

describe("resumeOf", () => {
  const r = { tab: "t1", url: "https://slow.test/", at: 0 };
  const old = modelTab({ url: "https://old.test/" });

  it("waits while the tab is at rest at its first page, and follows only the load of the address asked for", () => {
    expect(resumeOf(r, old, old.url, 10)).toBe("wait");
    expect(resumeOf(r, { ...old, loading: true, loadingUrl: "https://slow.test/" }, old.url, 10)).toBe("follow");
    expect(resumeOf(r, { ...old, loading: true, loadingUrl: "https://bank.example/" }, old.url, 10)).toBe("drop");
    expect(resumeOf(r, { ...old, loading: true }, old.url, 10)).toBe("drop");
  });

  it("lets go of a tab gone, an agent's, failed, moved or already there, and of a record too old", () => {
    expect(resumeOf(r, undefined, "", 10)).toBe("drop");
    expect(resumeOf(r, { ...old, agent: "c_x" }, old.url, 10)).toBe("drop");
    expect(resumeOf(r, { ...old, loadError: "net::ERR_NAME_NOT_RESOLVED" }, old.url, 10)).toBe("drop");
    expect(resumeOf(r, { ...old, url: "https://elsewhere.test/" }, old.url, 10)).toBe("drop");
    expect(resumeOf(r, { ...old, url: "https://slow.test/" }, "https://slow.test/", 10)).toBe("drop");
    expect(resumeOf(r, old, old.url, OPEN_FRESH_MS + 1)).toBe("drop");
  });
});

describe("the record's store", () => {
  const onOld = (): World => ({ tabs: [person(1, { url: "https://old.test/" })], active: "t1" });

  it("shows the page on screen when it cannot be read", async () => {
    vi.useFakeTimers();
    const state = new Map<string, unknown>([[OPEN_KEY, { tab: "t1", url: "https://slow.test/", at: Date.now() }]]);
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    await start(backend(onOld()), {}, state, (s) => { s.stateReadFails = true; });
    expect(field().props.value).toBe("https://old.test/");
    expect(warn).toHaveBeenCalledWith("browser: the last open was not read", expect.anything());
    warn.mockRestore();
  });

  it("never deletes a newer record, written since by another window of Papote", async () => {
    vi.useFakeTimers();
    const state = new Map<string, unknown>([[OPEN_KEY, { tab: "t1", url: "https://slow.test/", at: Date.now() }]]);
    await start(backend(onOld()), {}, state);
    expect(field().props.value).toBe("https://slow.test/");
    const newer = { tab: "t1", url: "https://other.test/", at: Date.now() + 4000 };
    shell.state.set(OPEN_KEY, newer);
    await vi.advanceTimersByTimeAsync(OPEN_FRESH_MS + 1000); // the record this view took up is too old: it lets it go
    expect(field().props.value).toBe("https://old.test/");
    expect(shell.state.get(OPEN_KEY)).toEqual(newer);
  });

  it("opens still when it cannot be written", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    await start(backend(onOld()), {}, new Map(), (s) => { s.stateWriteFails = true; });
    await send(field(), "submit", { value: "slow.test" });
    expect(shell.calls.some((c) => c.handler === "page.open")).toBe(true);
    await vi.waitFor(() => { expect(warn).toHaveBeenCalledWith("browser: the last open was not kept", expect.anything()); });
    warn.mockRestore();
  });
});
