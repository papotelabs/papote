import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, LOG_APPEND_MAX_BYTES, LOG_COMMANDS, type LogLinkEvent, type LogMatchOptions } from "../src/index";
import type { WorkerMessage } from "../src/protocol";
import { createLogAppender } from "../src/view/logAppender";
import { createView, type Port } from "../src/view/view";

function fakePort() {
  const posted: WorkerMessage[] = [];
  const port: Port = { postMessage: (message) => { posted.push(message); }, addEventListener: () => undefined };
  return { port, posted };
}

describe("ui-log", () => {
  it("is a component with its L1 and L2 props, events and commands", () => {
    expect(COMPONENTS["ui-log"]).toEqual({
      props: ["log", "label", "feed", "timestamps", "wrap", "lineNumbers", "follow", "ansi", "detectLevel", "maxLines", "density", "toolbar", "cwd", "placeholder", "announce"],
      events: ["ready", "follow", "scroll", "dropped", "cleared", "error", "link", "find", "filter", "options", "selection"],
      children: false,
    });
    expect(LOG_COMMANDS).toEqual(["append", "clear", "divider", "reveal", "follow", "find.open", "find.close", "filter.set", "select"]);
  });

  it("types the L2 events and commands: link, find, filter, options, selection", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const log = v.el("ui-log", { log: "run-1", label: "Log of dev", wrap: true, cwd: "crates", announce: "summary", timestamps: "elapsed" }, [], {
      link: (p) => {
        expectTypeOf(p).toEqualTypeOf<LogLinkEvent>();
        if (p.kind === "path") expectTypeOf(p.resolved).toEqualTypeOf<string | undefined>();
        else expectTypeOf(p.href).toEqualTypeOf<string>();
      },
      find: (p) => { expectTypeOf(p.options).toEqualTypeOf<LogMatchOptions>(); expectTypeOf(p.count).toEqualTypeOf<number | undefined>(); },
      filter: (p) => { expectTypeOf(p.shown).toEqualTypeOf<number>(); expectTypeOf(p.levels).toEqualTypeOf<("error" | "warn" | "info" | "debug" | "trace")[]>(); },
      options: (p) => { expectTypeOf(p.wrap).toEqualTypeOf<boolean>(); expectTypeOf(p.timestamps).toEqualTypeOf<"off" | "time" | "elapsed">(); },
      selection: (p) => { expectTypeOf(p).toEqualTypeOf<{ from: number; to: number; lines: number }>(); },
    });
    v.command(log, "find.open", { query: "proxy", options: { regexp: true } });
    v.command(log, "filter.set", { levels: ["error", "warn"] });
    v.command(log, "filter.set", { text: "vite", options: { caseSensitive: true } });
    v.command(log, "select", { from: 3, to: 9 });
    v.command(log, "find.close");
    // @ts-expect-error -- a level the widget does not know
    v.command(log, "filter.set", { levels: ["fatal"] });
    // @ts-expect-error -- select needs both ends
    v.command(log, "select", { from: 3 });
    expect(posted.map((m) => (m as { name: string }).name)).toEqual(["find.open", "filter.set", "filter.set", "select", "find.close", "filter.set", "select"]);
  });

  it("types its commands and events, and posts them to the node", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const log = v.el("ui-log", { log: "run-1", label: "Log of dev", feed: "log.chunk" }, [], {
      ready: (p) => { expectTypeOf(p).toEqualTypeOf<{ first: number; total: number; held: number }>(); },
      dropped: (p) => { expectTypeOf(p.first).toEqualTypeOf<number>(); },
    });
    v.command(log, "append", { text: "a\n", stream: "stderr" });
    v.command(log, "append", { lines: [{ text: "built", level: "error" }] });
    v.command(log, "divider", { label: "Restarted", tone: "neutral" });
    v.command(log, "clear");
    expect(posted.map((m) => (m as { name: string }).name)).toEqual(["append", "append", "divider", "clear"]);
  });
});

describe("logAppender", () => {
  function setup() {
    const sent: unknown[] = [];
    const timers: (() => void)[] = [];
    const appender = createLogAppender((args) => { sent.push(args); }, { later: (fn) => { timers.push(fn); } });
    const tick = () => { for (const fn of timers.splice(0)) fn(); };
    return { sent, appender, tick };
  }

  it("coalesces writes of one stream into one append per flush", () => {
    const { sent, appender, tick } = setup();
    for (let i = 0; i < 500; i += 1) appender.write(`line ${i}\n`, { stream: "stdout" });
    expect(sent).toEqual([]);
    tick();
    expect(sent).toHaveLength(1);
    expect((sent[0] as { text: string }).text.split("\n")).toHaveLength(501);
  });

  it("keeps streams, lines and close in order", () => {
    const { sent, appender, tick } = setup();
    appender.write("out", { stream: "stdout" });
    appender.write("err\n", { stream: "stderr" });
    appender.lines([{ text: "built" }]);
    appender.close();
    tick();
    expect(sent).toEqual([{ text: "out", stream: "stdout" }, { text: "err\n", stream: "stderr" }, { lines: [{ text: "built" }] }, { close: true }]);
  });

  it("cuts a large write under the widget's limit", () => {
    const { sent, appender } = setup();
    appender.write("x".repeat(LOG_APPEND_MAX_BYTES));
    appender.flush();
    expect(sent.length).toBeGreaterThan(1);
    for (const s of sent) expect(JSON.stringify(s).length).toBeLessThan(LOG_APPEND_MAX_BYTES);
  });
});
