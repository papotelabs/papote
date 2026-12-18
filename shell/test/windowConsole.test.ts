// @vitest-environment jsdom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import {
  BATCH_MAX,
  BUFFER_MAX,
  SEND_INTERVAL_MS,
  TEXT_MAX,
  createWindowConsole,
  formatArgs,
  formatValue,
  redact,
  type ReportSender,
  type WindowConsole,
} from "../src/api/windowConsole";

const TOKEN = "a1b2c3d4".repeat(8); // 64 lowercase hex, as the launch token

interface Fake {
  error: ReturnType<typeof vi.fn>;
  warn: ReturnType<typeof vi.fn>;
  console: Console;
}

function fakeConsole(): Fake {
  const error = vi.fn();
  const warn = vi.fn();
  return { error, warn, console: { error, warn } as unknown as Console };
}

interface FakeSender extends ReportSender {
  calls: { window: string; entries: { text: string }[] }[];
  open: boolean;
  fail: boolean;
  opened: () => void;
}

function fakeSender(): FakeSender {
  const handlers = new Set<() => void>();
  const sender: FakeSender = {
    calls: [],
    open: true,
    fail: false,
    isOpen: () => sender.open,
    send: (params) => {
      sender.calls.push({ window: params.window, entries: params.entries.map((e) => ({ text: e.text })) });
      return sender.fail ? Promise.reject(new Error("down")) : Promise.resolve({});
    },
    onOpen: (handler) => {
      handlers.add(handler);
      return () => handlers.delete(handler);
    },
    opened: () => {
      sender.open = true;
      for (const handler of handlers) handler();
    },
  };
  return sender;
}

describe("redact", () => {
  it("hides the launch token and any run of 32+ hex chars", () => {
    expect(redact(`token ${TOKEN} end`)).toBe("token [redacted] end");
    expect(redact(`x${"F".repeat(40)}`)).toBe("x[redacted]");
  });

  it.each([
    ["Bearer abc.def-123", "[redacted]"],
    ["sk-abcdefgh12345678", "[redacted]"],
    ["ghp_abcdefABCDEF1234567890", "[redacted]"],
    ["gho_abcdefABCDEF1234567890", "[redacted]"],
    ["github_pat_11ABC_def123456", "[redacted]"],
    ["xoxb-123-456-abcdef", "[redacted]"],
    ["AKIAIOSFODNN7EXAMPLE", "[redacted]"],
    [["eyJ" + "hbGciOiJIUzI1NiJ9", "eyJ" + "zdWIiOiIxMjMifQ", "sig_nature-1"].join("."), "[redacted]"],
  ])("hides %s", (secret, expected) => {
    expect(redact(`before ${secret} after`)).toBe(`before ${expected} after`);
  });

  it("hides the value after token=, password=, secret=, api_key=, apikey= and authorization:", () => {
    expect(redact("GET /x?token=abc123&y=1")).toBe("GET /x?token=[redacted]&y=1");
    expect(redact("password=hunter2 ok")).toBe("password=[redacted] ok");
    expect(redact("secret='a b'")).toBe("secret=[redacted]");
    expect(redact("api_key=zzz apikey=yyy")).toBe("api_key=[redacted] apikey=[redacted]");
    expect(redact("authorization: Bearer abc")).toBe("authorization: [redacted]");
    expect(redact('{"password":"p w"}')).toBe('{"password":[redacted]}');
  });

  it("leaves ordinary text alone", () => {
    const text = "Failed to fetch /api/tasks (task-force) at line 12: token expired, 31 hex abcdef0123456789abcdef012345678";
    expect(redact(text)).toBe(text);
  });
});

describe("formatValue", () => {
  it("shows strings as is, Errors as name: message, others as JSON-like text", () => {
    expect(formatValue("plain")).toBe("plain");
    expect(formatValue(new TypeError("bad"))).toBe("TypeError: bad");
    expect(formatValue({ a: 1, b: ["x", null] })).toBe('{a: 1, b: ["x", null]}');
    expect(formatValue(undefined)).toBe("undefined");
  });

  it("survives circular structures, BigInt, symbols and throwing getters", () => {
    const circular: Record<string, unknown> = { name: "c" };
    circular.self = circular;
    expect(formatValue(circular)).toBe("{name: \"c\", self: [Circular]}");
    expect(formatValue(10n)).toBe("10n");
    expect(formatValue(Symbol("s"))).toBe("Symbol(s)");
    const getter = {
      get boom(): string {
        throw new Error("no");
      },
      ok: 1,
    };
    expect(formatValue(getter)).toBe("{boom: [Throws], ok: 1}");
    const proxy = new Proxy({}, { ownKeys: () => { throw new Error("no"); } });
    expect(formatValue(proxy)).toBe("[Unserializable]");
  });

  it("shows a DOM node by its tag and cuts depth", () => {
    expect(formatValue(document.createElement("DIV"))).toBe("<div>");
    expect(formatValue({ a: { b: { c: { d: 1 } } } })).toBe("{a: {b: {c: [Object]}}}");
  });
});

describe("formatArgs", () => {
  it("joins with spaces, caps the text and trims the stack", () => {
    expect(formatArgs(["a", 1, { b: 2 }]).text).toBe("a 1 {b: 2}");
    expect(formatArgs(["x".repeat(5000)]).text.length).toBeLessThanOrEqual(TEXT_MAX + 1);
    const error = new Error("boom");
    error.stack = Array.from({ length: 20 }, (_, i) => `at line ${i} ${"y".repeat(300)}`).join("\n");
    const { stack } = formatArgs(["context", error]);
    expect(stack?.split("\n").length).toBeLessThanOrEqual(6);
    expect(stack?.length).toBeLessThanOrEqual(1001);
  });

  it("redacts text and stack", () => {
    const error = new Error(`bad ${TOKEN}`);
    error.stack = `Error: bad ${TOKEN}\n    at x`;
    const out = formatArgs([error, `Bearer abc`]);
    expect(out.text).toBe("Error: bad [redacted] [redacted]");
    expect(out.stack).not.toContain(TOKEN);
  });
});

describe("the reporter", () => {
  let fake: Fake;
  let reporter: WindowConsole;
  let nowValue: number;

  beforeEach(() => {
    vi.useFakeTimers();
    fake = fakeConsole();
    nowValue = 1000;
    reporter = createWindowConsole({ console: fake.console, now: () => nowValue });
    expect(reporter.install()).toBe(true);
  });

  afterEach(() => {
    reporter.uninstall();
    vi.useRealTimers();
  });

  it("calls the original console first, with the same arguments, and records", () => {
    const original = fake.error;
    const arg = { x: 1 };
    fake.console.error("oops", arg);
    fake.console.warn("careful");
    expect(original).toHaveBeenCalledWith("oops", arg);
    expect(fake.warn).toHaveBeenCalledWith("careful");
    expect(reporter.pending().map((e) => [e.level, e.source, e.text, e.time])).toEqual([
      ["error", "console", "oops {x: 1}", 1000],
      ["warn", "console", "careful", 1000],
    ]);
  });

  it("does nothing when the original throws, and still records", () => {
    fake.error.mockImplementation(() => { throw new Error("native"); });
    expect(() => { fake.console.error("x"); }).not.toThrow();
    expect(reporter.pending()).toHaveLength(1);
  });

  it("captures an uncaught error with its place and stack", () => {
    const error = new Error("kaput");
    window.dispatchEvent(new ErrorEvent("error", { message: "Uncaught Error: kaput", filename: "app.js", lineno: 3, colno: 9, error }));
    const [entry] = reporter.pending();
    expect(entry?.source).toBe("error");
    expect(entry?.text).toBe("Uncaught Error: kaput (app.js:3:9)");
    expect(entry?.stack).toContain("kaput");
  });

  it("captures an unhandled rejection: an Error, and any other value", () => {
    const event = (reason: unknown) => Object.assign(new Event("unhandledrejection"), { reason });
    window.dispatchEvent(event(new RangeError("range")));
    window.dispatchEvent(event({ code: 7 }));
    const [first, second] = reporter.pending();
    expect(first?.source).toBe("unhandledrejection");
    expect(first?.text).toBe("RangeError: range");
    expect(first?.stack).toBeDefined();
    expect(second?.text).toBe("{code: 7}");
    expect(second?.stack).toBeUndefined();
  });

  it("captures a resource that failed to load, without its query", () => {
    const image = document.createElement("img");
    image.setAttribute("src", "http://x.test/a.png?token=abc");
    document.body.append(image);
    image.dispatchEvent(new Event("error"));
    image.remove();
    expect(reporter.pending()[0]?.text).toBe("Failed to load <img> http://x.test/a.png");
  });

  it("redacts before the entry is made", () => {
    fake.console.error(`launch ${TOKEN}`);
    expect(JSON.stringify(reporter.pending())).not.toContain(TOKEN);
  });

  it("keeps at most 200 entries, dropping the oldest", () => {
    for (let i = 0; i < BUFFER_MAX + 30; i++) fake.console.error(`e${i}`);
    const pending = reporter.pending();
    expect(pending).toHaveLength(BUFFER_MAX);
    expect(pending[0]?.text).toBe("e30");
  });

  it("sends in batches: at most 50 entries per call and one call per interval", async () => {
    const sender = fakeSender();
    reporter.attach(sender);
    for (let i = 0; i < 120; i++) fake.console.error(`e${i}`);
    expect(sender.calls).toHaveLength(0); // never one message per log line
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS - 1);
    expect(sender.calls).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(1);
    expect(sender.calls).toHaveLength(1);
    expect(sender.calls[0]?.entries).toHaveLength(BATCH_MAX);
    expect(sender.calls[0]?.window).toMatch(/^[A-Za-z0-9_-]{1,64}$/);
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    expect(sender.calls.map((c) => c.entries.length)).toEqual([50, 50, 20]);
    expect(reporter.pending()).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS * 3);
    expect(sender.calls).toHaveLength(3);
  });

  it("keeps entries while the connection is down and sends them once it opens", async () => {
    const sender = fakeSender();
    sender.open = false;
    reporter.attach(sender);
    fake.console.warn("early");
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS * 3);
    expect(sender.calls).toHaveLength(0);
    expect(reporter.pending()).toHaveLength(1);
    sender.opened();
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    expect(sender.calls).toHaveLength(1);
    expect(reporter.pending()).toHaveLength(0);
  });

  it("entries made before a sender is attached are sent after", async () => {
    fake.console.error("boot");
    const sender = fakeSender();
    reporter.attach(sender);
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    expect(sender.calls[0]?.entries.map((e) => e.text)).toEqual(["boot"]);
  });

  it("keeps the batch after a failed send, retries, and does not log the failure", async () => {
    const sender = fakeSender();
    sender.fail = true;
    reporter.attach(sender);
    fake.console.error("lost?");
    const before = fake.error.mock.calls.length;
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    expect(sender.calls).toHaveLength(1);
    expect(reporter.pending()).toHaveLength(1);
    expect(fake.error.mock.calls).toHaveLength(before);
    sender.fail = false;
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    expect(sender.calls).toHaveLength(2);
    expect(reporter.pending()).toHaveLength(0);
  });

  it("keeps and retries the batch after a transport failure (disconnected)", async () => {
    const sender = fakeSender();
    let failing = true;
    sender.send = (params) => {
      sender.calls.push({ window: params.window, entries: params.entries.map((e) => ({ text: e.text })) });
      return failing
        ? Promise.reject(new RpcFailure({ code: codes.disconnected, message: "closed" }))
        : Promise.resolve({});
    };
    reporter.attach(sender);
    fake.console.error("keep");
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS * 2);
    expect(sender.calls).toHaveLength(2);
    expect(reporter.pending()).toHaveLength(1);
    expect(reporter.dropped()).toBe(0);
    failing = false;
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    expect(reporter.pending()).toHaveLength(0);
  });

  it("drops a batch the server refuses (invalid params), without logging, and sends later entries", async () => {
    const sender = fakeSender();
    let refuse = true;
    sender.send = (params) => {
      sender.calls.push({ window: params.window, entries: params.entries.map((e) => ({ text: e.text })) });
      return refuse
        ? Promise.reject(new RpcFailure({ code: codes.invalidParams, message: "bad batch" }))
        : Promise.resolve({});
    };
    reporter.attach(sender);
    fake.console.error("bad");
    const before = fake.error.mock.calls.length;
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    expect(sender.calls).toHaveLength(1);
    expect(reporter.pending()).toHaveLength(0);
    expect(reporter.dropped()).toBe(1);
    expect(fake.error.mock.calls).toHaveLength(before);
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS * 3);
    expect(sender.calls).toHaveLength(1); // no retry
    refuse = false;
    fake.console.error("later");
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS);
    expect(sender.calls.map((c) => c.entries.map((e) => e.text))).toEqual([["bad"], ["later"]]);
    expect(reporter.pending()).toHaveLength(0);
  });

  it("does not capture what the sender logs, nor loop", async () => {
    const sender = fakeSender();
    const send = sender.send.bind(sender);
    sender.send = (params) => {
      fake.console.error("sender noise");
      return send(params);
    };
    reporter.attach(sender);
    fake.console.error("real");
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS * 4);
    expect(sender.calls).toHaveLength(1);
    expect(sender.calls[0]?.entries.map((e) => e.text)).toEqual(["real"]);
    expect(reporter.pending()).toHaveLength(0);
  });

  it("survives a sender that throws", async () => {
    const sender = fakeSender();
    sender.send = () => { throw new Error("sync"); };
    reporter.attach(sender);
    fake.console.error("x");
    await vi.advanceTimersByTimeAsync(SEND_INTERVAL_MS * 2);
    expect(reporter.pending()).toHaveLength(1);
  });

  it("restores the console on uninstall", () => {
    const wrapped = fake.console.error;
    expect(wrapped).not.toBe(fake.error);
    reporter.uninstall();
    expect(fake.console.error).toBe(fake.error);
  });

  it("falls back silently when the console cannot be written", () => {
    const frozen = Object.freeze({ error: vi.fn(), warn: vi.fn() }) as unknown as Console;
    const other = createWindowConsole({ console: frozen });
    expect(() => other.install()).not.toThrow();
    other.uninstall();
  });
});

describe("the reporter outside the main frame", () => {
  it("does nothing when window.top is not the window", () => {
    const fake = fakeConsole();
    const addEventListener = vi.fn();
    const win = { top: {}, addEventListener, removeEventListener: vi.fn() } as unknown as Window & typeof globalThis;
    const reporter = createWindowConsole({ win, console: fake.console });
    expect(reporter.install()).toBe(false);
    expect(Reflect.get(fake.console, "error")).toBe(fake.error);
    expect(addEventListener).not.toHaveBeenCalled();
  });
});
