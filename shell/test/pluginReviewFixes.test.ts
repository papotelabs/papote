// Fixes in shell/src/plugins (review S10, 2026-12-07): a watch the server grants after the view
// ended is ended at once; commands for a node removed before it was drawn go with it; a Blob or
// another clone-only object counts its size; a removed plugin's feed routes go; only a handler's
// own error (-32006) passes its `data` on; and the view prelude names WebSocketStream and the
// other connection globals, and takes any "socket" or "transport" global too.

import { describe, expect, it } from "vitest";
import PRELUDE from "../public/view-prelude.js?raw";
import { RpcFailure } from "../src/api/rpc";
import { HostCalls, type HostPorts } from "../src/plugins/hostCalls";
import { jsonByteLength, MAX_MESSAGE_BYTES } from "../src/plugins/limits";
import { ViewRuntime } from "../src/plugins/runtime";
import { callError, HANDLER_ERROR } from "../src/plugins/runtimeErrors";
import { ViewEvents } from "../src/plugins/viewEvents";
import { REMOVED_GLOBALS, REMOVED_NAVIGATOR, REMOVED_PATTERN } from "../src/plugins/workerPrelude";
import { FakeWorker } from "./fakes";

describe("a watch answered after its view ended", () => {
  it("is ended at once, and the call fails", async () => {
    const sent: string[] = [];
    let grant: () => void = () => undefined;
    const ports: HostPorts = {
      watch: () => { sent.push("watch"); return new Promise((resolve) => { grant = () => { resolve({}); }; }); },
      unwatch: (params) => { sent.push(`unwatch ${params.id}`); return Promise.resolve({}); },
      reveal: () => Promise.resolve({ opened: "/" }),
    };
    const calls = new HostCalls(ports, "dev", "files");
    const pending = calls.call("papote:watch", { id: "w1", paths: ["src"] });
    calls.end();
    grant();
    await expect(pending).rejects.toThrow(/ended/);
    expect(sent).toHaveLength(2);
    expect(sent[1]).toMatch(/^unwatch v\d+\.w1$/);
  });
});

describe("commands waiting for a node", () => {
  it("go with the node when it is removed before it is drawn", async () => {
    const worker = new FakeWorker();
    const rt = new ViewRuntime(
      { load: () => Promise.resolve(""), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined },
      { slot: "shell.tab", context: {} },
    );
    await rt.start();
    const editor = { id: "e", kind: "element", tag: "ui-code-editor", props: { doc: "a", path: "a.rs", source: "ed" }, events: [], children: [] };
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: editor }] });
    worker.emit({ t: "command", node: "e", name: "reveal", args: { line: 3 } });
    worker.emit({ t: "mutations", records: [{ op: "remove", parent: "~", index: 0 }] });
    // The same id drawn again later starts with no commands of the node that went.
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: editor }] });
    const got: string[] = [];
    rt.registerTarget("e", (name) => { got.push(name); return true; });
    expect(got).toEqual([]);
  });
});

describe("the size of a message", () => {
  it("counts a Blob's bytes", () => {
    const blob = new Blob([new Uint8Array(2 * MAX_MESSAGE_BYTES)]);
    expect(jsonByteLength({ t: "mutations", records: [{ blob }] }, MAX_MESSAGE_BYTES)).toBeGreaterThan(MAX_MESSAGE_BYTES);
    expect(jsonByteLength(new Map([["a", blob]]), MAX_MESSAGE_BYTES)).toBeGreaterThan(MAX_MESSAGE_BYTES);
  });

  it("refuses a clone-only object it cannot size, and still counts plain ones", () => {
    class Bitmap { readonly width = 1; }
    expect(jsonByteLength({ image: new Bitmap() }, MAX_MESSAGE_BYTES)).toBe(Number.POSITIVE_INFINITY);
    expect(jsonByteLength({ at: new Date(0), list: [1, 2], bare: Object.create(null) as object }, MAX_MESSAGE_BYTES)).toBeLessThan(100);
  });
});

describe("feed routes", () => {
  it("go when their plugin is removed from the workspace", () => {
    const events = new ViewEvents();
    const fed: unknown[] = [];
    events.setFeed("dev", "runner", "run.output", (data) => { fed.push(data); });
    events.setFeed("dev", "git", "log", () => undefined);
    events.dropFeeds("dev", "runner");
    expect(events.feedCount()).toBe(1);
    const heard: string[] = [];
    events.add("dev", "runner", { viewEvent: (name) => { heard.push(name); } });
    events.deliver({ workspace: "dev", plugin: "runner", name: "run.output", data: "x" });
    expect(fed).toEqual([]);
    expect(heard).toEqual(["run.output"]);
  });
});

describe("a failed call told to a view", () => {
  it("passes the handler's own error only for -32006", () => {
    const data = { code: "nope", message: "handler said no", data: { why: 1 } };
    expect(callError(new RpcFailure({ code: HANDLER_ERROR, message: "handler error", data }))).toEqual({ code: "nope", message: "handler said no", data: { why: 1 } });
    expect(callError(new RpcFailure({ code: -32002, message: "refused", data }))).toEqual({ code: -32002, message: "refused" });
    // A failed `conversation.start` that started some: they reach the view, and nothing else of the server's data does.
    const started = [{ id: "c_1", title: "Fix" }];
    expect(callError(new RpcFailure({ code: -32001, message: "partial", data: { started, secret: 1 } }))).toEqual({ code: -32001, message: "partial", data: { started } });
    expect(callError(new RpcFailure({ code: -32001, message: "partial", data: { started: "x" } }))).toEqual({ code: -32001, message: "partial" });
  });
});

describe("the view prelude's lists", () => {
  /** The names a `var NAME = [...]` of the prelude lists. */
  const listed = (name: string): string[] => {
    const found = new RegExp(`var ${name} = \\[([^\\]]*)\\]`).exec(PRELUDE)?.[1] ?? "";
    return Array.from(found.matchAll(/"([^"]+)"/g), (m) => m[1] ?? "");
  };

  it("are the module's, WebSocketStream and Chromium's file system included", () => {
    expect(listed("REMOVED_GLOBALS")).toEqual([...REMOVED_GLOBALS]);
    expect(listed("REMOVED_NAVIGATOR")).toEqual([...REMOVED_NAVIGATOR]);
    expect(PRELUDE).toContain(`var REMOVED_PATTERN = ${String(REMOVED_PATTERN)};`);
    for (const name of ["WebSocketStream", "webkitRequestFileSystem", "webkitResolveLocalFileSystemURL", "TCPSocket"]) expect(REMOVED_GLOBALS).toContain(name);
    expect(REMOVED_NAVIGATOR).toContain("storageBuckets");
  });

  it("removes a connection global no list names yet", () => {
    const proto: Record<string, unknown> = { FutureSocketThing: () => "net" };
    const scope = Object.create(proto) as Record<string, unknown>;
    scope.WebSocketStream = () => "net";
    scope.NewTransport = () => "net";
    scope.postMessage = () => "kept";
    scope.navigator = { storageBuckets: {}, userAgent: "kept" };
    // eslint-disable-next-line @typescript-eslint/no-implied-eval, @typescript-eslint/no-unsafe-call -- the prelude's own text, against a fake global
    new Function("globalThis", PRELUDE)(scope);
    expect(scope.WebSocketStream).toBeUndefined();
    expect(scope.NewTransport).toBeUndefined();
    expect(proto.FutureSocketThing).toBeUndefined();
    expect(scope.postMessage).toBeTypeOf("function");
    expect((scope.navigator as Record<string, unknown>).storageBuckets).toBeUndefined();
  });
});
