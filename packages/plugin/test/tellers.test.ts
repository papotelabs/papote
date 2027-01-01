// The tellers (view/tellers.ts): `ReadTeller` tells a read's failure once, `tellWrite` a write's
// start only when it is slow, and `notLoaded` / `notLoadedPage` build the place that could not load.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ShellMessage, WorkerMessage } from "../src/protocol";

const posted: WorkerMessage[] = [];
let listener: ((event: { data: unknown }) => void) | null = null;
vi.stubGlobal("postMessage", (message: WorkerMessage) => { posted.push(message); });
vi.stubGlobal("addEventListener", (_type: string, fn: (event: { data: unknown }) => void) => { listener = fn; });

const { el, notLoaded, notLoadedPage, ReadTeller, SLOW_MS, tellWrite } = await import("../src/view/index.js");

const shell = (message: ShellMessage) => { listener?.({ data: message }); };
const toasts = () => posted.filter((m) => m.t === "toast");

beforeEach(() => {
  // The first helper makes the worker's view, which listens from then on.
  el("ui-text");
  shell({ t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" });
  posted.length = 0;
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

describe("ReadTeller", () => {
  it("tells a failure in its toast with Retry, and not again while it stays the same", () => {
    const run = vi.fn();
    const teller = new ReadTeller("pages");
    teller.end("Could not list the pages: denied", false, { label: "Retry", run });
    teller.end("Could not list the pages: denied", false, { label: "Retry", run });
    expect(toasts()).toEqual([{ t: "toast", id: "pages", text: "Could not list the pages: denied", tone: "danger", cause: "Could not list the pages: denied", action: { label: "Retry" } }]);
    shell({ t: "toast-action", id: "pages" });
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("tells it again when the person asked, when it changed, and after a read that worked", () => {
    const retry = { label: "Réessayer", run: () => undefined };
    const teller = new ReadTeller("pages");
    teller.end("denied", false, retry);
    teller.end("denied", true, retry);
    teller.end("timed out", false, retry);
    teller.end(null, true, retry);
    expect(toasts().map((m) => m.text)).toEqual(["denied", "denied", "timed out"]);
    teller.end("timed out", false, retry);
    expect(toasts()).toHaveLength(4);
    expect(toasts().at(-1)).toMatchObject({ id: "pages", action: { label: "Réessayer" } });
  });

  it("forgets what it told: the next failure is a new one", () => {
    const retry = { label: "Retry", run: () => undefined };
    const teller = new ReadTeller("page");
    teller.end("denied", false, retry);
    teller.forget();
    teller.end("denied", false, retry);
    expect(toasts()).toHaveLength(2);
  });
});

describe("tellWrite", () => {
  it("says nothing of a write that ends before SLOW_MS", () => {
    const telling = tellWrite("save", "Saving the page…");
    vi.advanceTimersByTime(SLOW_MS - 1);
    expect(telling.done("Page saved")).toBe(false);
    vi.advanceTimersByTime(SLOW_MS);
    expect(toasts()).toEqual([]);
  });

  it("tells the start once the write has run for SLOW_MS, then its end in the same toast", () => {
    const telling = tellWrite("save", "Saving the page…");
    vi.advanceTimersByTime(SLOW_MS);
    expect(toasts()).toEqual([{ t: "toast", id: "save", text: "Saving the page…", tone: "neutral" }]);
    expect(telling.done("Page saved")).toBe(true);
    expect(toasts().at(-1)).toEqual({ t: "toast", id: "save", text: "Page saved" });
  });

  it("tells a failure in that toast, whether or not the start was told", () => {
    const quick = tellWrite("save", "Saving the page…");
    quick.failed("Page not saved: denied");
    vi.advanceTimersByTime(SLOW_MS);
    expect(toasts()).toEqual([{ t: "toast", id: "save", text: "Page not saved: denied", tone: "danger", cause: "Page not saved: denied" }]);
    const slow = tellWrite("delete", "Deleting the page…");
    vi.advanceTimersByTime(SLOW_MS);
    slow.failed("Page not deleted: denied");
    expect(toasts().slice(1)).toEqual([
      { t: "toast", id: "delete", text: "Deleting the page…", tone: "neutral" },
      { t: "toast", id: "delete", text: "Page not deleted: denied", tone: "danger", cause: "Page not deleted: denied" },
    ]);
  });
});

describe("notLoaded", () => {
  it("names what is missing in the muted colour, with a Retry button that runs", () => {
    const run = vi.fn();
    const node = notLoaded("Pages not loaded", { label: "Retry", run });
    expect(node).toMatchObject({ tag: "ui-stack", props: { gap: 1 } });
    const [what, row] = node.children;
    expect(what).toMatchObject({ tag: "ui-text", props: { emphasis: "low", size: "small" }, children: [{ kind: "text", data: "Pages not loaded" }] });
    const button = row?.kind === "element" ? row.children[0] : undefined;
    expect(row).toMatchObject({ tag: "ui-row" });
    expect(button).toMatchObject({ tag: "ui-button", props: { size: "small", emphasis: "low", icon: "refresh-cw" }, events: ["press"], children: [{ data: "Retry" }] });
    shell({ t: "event", node: button?.id ?? "", name: "press", payload: null });
    expect(run).toHaveBeenCalledTimes(1);
  });
});

describe("notLoadedPage", () => {
  it("is the empty state titled with what is missing, with Retry alone", () => {
    const run = vi.fn();
    const node = notLoadedPage("Page not loaded", { label: "Retry", run });
    expect(node).toMatchObject({ tag: "ui-empty", props: { title: "Page not loaded" } });
    expect(node.props).not.toHaveProperty("text");
    expect(node.children).toHaveLength(1);
    expect(node.children[0]).toMatchObject({ tag: "ui-button", props: { size: "small", emphasis: "low", icon: "refresh-cw" }, children: [{ data: "Retry" }] });
    shell({ t: "event", node: node.children[0]?.id ?? "", name: "press", payload: null });
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("adds a hint that is not empty, and more ways out after Retry", () => {
    const retry = { label: "Retry", run: () => undefined };
    const back = el("ui-button", {}, ["All pages"]);
    const node = notLoadedPage("Changes not loaded", retry, { hint: "Is git installed?", more: [back] });
    expect(node.props).toEqual({ title: "Changes not loaded", text: "Is git installed?" });
    expect(node.children.map((c) => c.id)).toEqual([node.children[0]?.id, back.id]);
    expect(node.children).toHaveLength(2);
    expect(notLoadedPage("Changes not loaded", retry, { hint: "" }).props).toEqual({ title: "Changes not loaded" });
  });

  it("is the compact empty state when asked, for a panel", () => {
    const retry = { label: "Retry", run: () => undefined };
    expect(notLoadedPage("Diagnostics not loaded", retry, { compact: true }).props).toEqual({ title: "Diagnostics not loaded", compact: true });
  });
});
