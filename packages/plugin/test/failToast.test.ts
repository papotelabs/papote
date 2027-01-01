// `fail` and `started` (view/toasts.ts): a failure is a danger toast, with `lasting` a bell entry
// too, raised once however often the failure repeats; a start is a neutral toast its end replaces.

import { afterEach, describe, expect, it, vi } from "vitest";
import { freshToastId, isFreshToastId, TOAST_CAUSE_MAX } from "../src/protocol";
import { ASK_TITLE_MAX, NOTIFY_BODY_MAX, notifyProblem, type NotifyMessage } from "../src/viewAsks";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

function running() {
  const { port, posted, shell } = fakePort();
  const v = createView(port);
  shell(init);
  const notified = () => posted.filter((m): m is NotifyMessage => m.t === "notify");
  return { v, posted, shell, notified };
}

describe("fail", () => {
  it("shows a danger toast with a fresh id, and raises nothing in the bell", () => {
    const { v, posted, notified } = running();
    const id = v.fail("Could not list the pull requests");
    expect(posted).toEqual([{ t: "toast", id, text: "Could not list the pull requests", tone: "danger", cause: "Could not list the pull requests" }]);
    expect(v.fail("Could not save")).not.toBe(id);
    expect(notified()).toEqual([]);
  });

  it("makes fresh ids the shell tells from an author's: those stay the view's own", () => {
    const { v } = running();
    expect(v.fail("Could not save")).toBe(freshToastId(1));
    expect(v.toast("Saved")).toBe(freshToastId(2));
    expect(isFreshToastId(freshToastId(2))).toBe(true);
    for (const own of ["pulls", "toast-", "toast-1a", "my-toast-1", "toast-load"]) expect(isFreshToastId(own)).toBe(false);
  });

  it("replaces the toast of the same failure by its id", () => {
    const { v, posted } = running();
    expect(v.fail("Could not list the pull requests", { id: "pulls" })).toBe("pulls");
    expect(v.fail("Could not list the pull requests", { id: "pulls" })).toBe("pulls");
    expect(posted).toEqual([
      { t: "toast", id: "pulls", text: "Could not list the pull requests", tone: "danger", cause: "Could not list the pull requests" },
      { t: "toast", id: "pulls", text: "Could not list the pull requests", tone: "danger", cause: "Could not list the pull requests" },
    ]);
  });

  it("carries one action, run once when the shell says it was pressed", () => {
    const { v, posted, shell } = running();
    const retry = vi.fn();
    const id = v.fail("Could not fetch origin", { action: { label: "Retry", run: retry } });
    expect(posted.at(-1)).toEqual({ t: "toast", id, text: "Could not fetch origin", tone: "danger", cause: "Could not fetch origin", action: { label: "Retry" } });
    shell({ t: "toast-action", id });
    shell({ t: "toast-action", id });
    expect(retry).toHaveBeenCalledTimes(1);
  });

  it("carries the cause it was given, as text and cut, none for null; else its own text, whole", () => {
    const { v, posted } = running();
    const causes = () => posted.map((m) => (m as { cause?: string }).cause);
    v.fail("Could not fetch origin", { cause: new Error("exit 128") });
    v.fail("Could not fetch origin", { cause: "x".repeat(TOAST_CAUSE_MAX + 5) });
    v.fail("Could not fetch origin", { cause: { code: 128 } });
    v.fail("Name is required", { cause: null });
    v.toast("Saved");
    expect(causes()).toEqual(["exit 128", "x".repeat(TOAST_CAUSE_MAX), "Could not fetch origin", undefined, undefined]);
    const long = `Could not pull: ${"x".repeat(1000)}`;
    v.fail(long);
    v.fail("The scan failed", { lasting: true });
    expect(posted.filter((m) => m.t === "toast").slice(-2)).toMatchObject([{ cause: long }, { cause: "The scan failed" }]);
  });

  it("raises a lasting failure in the bell once for its id and text, however often it repeats", () => {
    const { v, posted, notified } = running();
    for (let i = 0; i < 4; i++) v.fail("The scan failed", { id: "scan", lasting: true });
    expect(posted.filter((m) => m.t === "toast")).toHaveLength(4);
    expect(notified()).toEqual([{ t: "notify", id: 1, title: "The scan failed" }]);
    // Another reason under the same id is another failure.
    v.fail("The scan timed out", { id: "scan", lasting: true });
    expect(notified().map((m) => m.title)).toEqual(["The scan failed", "The scan timed out"]);
  });

  it("raises it again once a toast or a start of that id said it was over", () => {
    const { v, notified } = running();
    v.fail("The scan failed", { id: "scan", lasting: true });
    v.started("Scan started", { id: "scan" });
    v.fail("The scan failed", { id: "scan", lasting: true });
    v.toast("Scan finished", { id: "scan" });
    v.fail("The scan failed", { id: "scan", lasting: true });
    expect(notified()).toHaveLength(3);
  });

  it("knows a lasting failure without an id by its text", () => {
    const { v, notified } = running();
    v.fail("The build failed", { lasting: true });
    v.fail("The build failed", { lasting: true });
    v.fail("The tests failed", { lasting: true });
    expect(notified().map((m) => m.title)).toEqual(["The build failed", "The tests failed"]);
  });

  it("cuts a long text to the bell's title and keeps it in the body, and raises nothing for an empty one", () => {
    const { v, notified } = running();
    const long = `Could not list the pull requests:\n${"x".repeat(NOTIFY_BODY_MAX)} \u{1F600}`;
    v.fail(long, { lasting: true });
    v.fail("  \n ", { lasting: true });
    expect(notified()).toHaveLength(1);
    const note = notified().at(0);
    expect(notifyProblem(note)).toBeNull();
    expect(note?.title).toHaveLength(ASK_TITLE_MAX);
    expect(note?.title.startsWith("Could not list the pull requests: xxx")).toBe(true);
    expect(note?.title.endsWith("…")).toBe(true);
    expect(note?.body).toHaveLength(NOTIFY_BODY_MAX);
    // Cut before an emoji, never through it.
    v.fail(`${"y".repeat(ASK_TITLE_MAX - 2)}\u{1F600}!`, { lasting: true });
    expect(notified().at(1)?.title).toBe(`${"y".repeat(ASK_TITLE_MAX - 2)}…`);
  });

  it("drops the bell's own refusal: the view goes on", async () => {
    const { v, posted, shell, notified } = running();
    v.fail("The scan failed", { id: "scan", lasting: true });
    shell({ t: "result", id: 1, ok: false, error: { code: -32001, message: "plugin.notify: too many notifications" } });
    await Promise.resolve();
    await Promise.resolve();
    expect(posted.some((m) => m.t === "error")).toBe(false);
    // Not asked again for the same failure.
    v.fail("The scan failed", { id: "scan", lasting: true });
    expect(notified()).toHaveLength(1);
  });
});

describe("the cause of a failure told without one", () => {
  afterEach(() => { vi.useRealTimers(); });

  /** A view whose call number `id` (its first unless said) the shell rejects with `message`, at the fake time. */
  async function failedCall(message: string, code: number | string = -32000) {
    vi.useFakeTimers({ now: 1_000_000 });
    const r = running();
    const sent = r.v.call("load").catch(() => undefined);
    const id = (r.posted.at(-1) as { id: number }).id;
    r.shell({ t: "result", id, ok: false, error: { code, message } });
    await sent;
    r.posted.length = 0;
    return r;
  }
  const causeOf = (posted: unknown[]) => (posted.filter((m) => (m as { t: string }).t === "toast").at(-1) as { cause?: string } | undefined)?.cause;

  it("takes the message of the call the toast's text holds, even a while later", async () => {
    const { v, posted } = await failedCall("fatal: not a git repository");
    vi.advanceTimersByTime(10_000);
    v.fail("Could not read the branches: fatal: not a git repository");
    expect(causeOf(posted)).toBe("fatal: not a git repository");
  });

  it("else the call that failed within a second; its own text after that", async () => {
    const { v, posted } = await failedCall("exit status 2");
    vi.advanceTimersByTime(500);
    v.fail("Could not read the branches");
    expect(causeOf(posted)).toBe("exit status 2");
    vi.advanceTimersByTime(1000);
    v.fail("Could not read the branches");
    expect(causeOf(posted)).toBe("Could not read the branches");
  });

  it("never an old one, even quoted", async () => {
    const { v, posted } = await failedCall("fatal: not a git repository");
    vi.advanceTimersByTime(60_000);
    v.fail("Could not read: fatal: not a git repository");
    expect(causeOf(posted)).toBe("Could not read: fatal: not a git repository");
  });

  it("an explicit cause wins, and a lasting failure carries the call's words over its own text", async () => {
    const { v, posted } = await failedCall("exit status 2");
    v.fail("Could not save", { cause: new Error("disk full") });
    expect(causeOf(posted)).toBe("disk full");
    v.fail("The scan failed", { lasting: true });
    expect(causeOf(posted)).toBe("exit status 2");
  });

  it("a danger toast carries it too; another tone never", async () => {
    const { v, posted } = await failedCall("exit status 2");
    v.toast("Saved");
    expect(causeOf(posted)).toBeUndefined();
    v.toast("Could not copy the file", { tone: "danger" });
    expect(causeOf(posted)).toBe("exit status 2");
  });

  it("never a call the person declined, nor one the closing view ended", async () => {
    const declined = await failedCall("The person cancelled.", "declined");
    declined.v.fail("Could not start the conversations");
    expect(causeOf(declined.posted)).toBe("Could not start the conversations");
    vi.useRealTimers();
    const { v, posted, shell } = running();
    const sent = v.call("load").catch(() => undefined);
    shell({ t: "dispose" });
    await sent;
    v.fail("Could not read the branches");
    expect(causeOf(posted)).toBe("Could not read the branches");
  });
});

describe("started", () => {
  it("shows a neutral toast with a fresh id", () => {
    const { v, posted, notified } = running();
    const id = v.started("Scan started");
    expect(posted).toEqual([{ t: "toast", id, text: "Scan started", tone: "neutral" }]);
    expect(notified()).toEqual([]);
  });

  it("takes an id, so the toast of the run's end replaces it", () => {
    const { v, posted } = running();
    expect(v.started("Fetching origin", { id: "fetch" })).toBe("fetch");
    expect(v.fail("Could not fetch origin", { id: "fetch" })).toBe("fetch");
    expect(posted).toEqual([
      { t: "toast", id: "fetch", text: "Fetching origin", tone: "neutral" },
      { t: "toast", id: "fetch", text: "Could not fetch origin", tone: "danger", cause: "Could not fetch origin" },
    ]);
  });
});
