// What added plugins ask for beyond their grants when the window connects (state/startGrants.ts):
// read on each `ready`, answers of an earlier connection dropped, a failed read asking nothing until
// the next connection, and the person's close dismissing what was left, one entry after another.

import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import type { NewGrant } from "../src/state/pluginReload";
import { createStartGrants } from "../src/state/startGrants";

const perms = (host: string): PluginPermissions => ({
  files: { read: [], write: [], cache: [] },
  programs: { always: [], detect: [] },
  network: [host],
  embed: [],
  secrets: [],
  host: [],
});

const answer = (plugin: string, host: string, ...workspaces: string[]): PluginReloadResult => ({
  plugin,
  version: "2.0.0",
  ungranted: workspaces.map((workspace) => ({ workspace, permissions: perms(host) })),
  heldBack: [],
});

/** A promise settled from outside, so a test waits on the answer it gives. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

function setup() {
  const reads: ReturnType<typeof deferred<readonly PluginReloadResult[]>>[] = [];
  const dismissed: NewGrant[] = [];
  const dismissFails = new Set<string>();
  let readyHandler: (() => void) | null = null;
  let dismissing = 0;
  let overlapped = false;
  const start = createStartGrants({
    read: () => {
      const d = deferred<readonly PluginReloadResult[]>();
      reads.push(d);
      return d.promise;
    },
    dismiss: async (g) => {
      dismissing++;
      if (dismissing > 1) overlapped = true;
      await Promise.resolve();
      dismissing--;
      if (dismissFails.has(g.plugin)) throw new RpcFailure({ code: codes.busy, message: "busy" });
      dismissed.push(g);
    },
    onReady: (handler) => {
      readyHandler = handler;
      return () => { readyHandler = null; };
    },
  });
  const ready = () => { readyHandler?.(); };
  /** Answers the last read and waits for it to be taken in. */
  const answerLast = async (plugins: readonly PluginReloadResult[]) => {
    const d = reads.at(-1);
    d?.resolve(plugins);
    await d?.promise;
    await Promise.resolve();
  };
  const failLast = async (error: unknown) => {
    const d = reads.at(-1);
    d?.reject(error);
    await d?.promise.catch(() => undefined);
    await Promise.resolve();
  };
  return { start, reads, dismissed, dismissFails, ready, answerLast, failLast, overlapped: () => overlapped, readyHandler: () => readyHandler };
}

describe("what plugins ask for when the window connects", () => {
  it("lists every workspace's new asks once connected, one entry per plugin and workspace", async () => {
    const t = setup();
    t.ready();
    expect(t.reads).toHaveLength(1);
    await t.answerLast([answer("browser", "page.example", "papote", "notes"), answer("files", "f.example", "papote")]);
    expect(t.start.ask()?.grants.map((g) => `${g.plugin}@${g.workspace}`)).toEqual(["browser@papote", "browser@notes", "files@papote"]);
    expect(t.start.showing()).toBe(false);
    t.start.show();
    expect(t.start.showing()).toBe(true);
  });

  it("asks nothing when nothing is listed", async () => {
    const t = setup();
    t.ready();
    await t.answerLast([]);
    expect(t.start.ask()).toBeNull();
    t.start.show();
    expect(t.start.showing()).toBe(false);
  });

  it("does not open twice: show while open changes nothing, and the same answer keeps the open dialog", async () => {
    const t = setup();
    t.ready();
    await t.answerLast([answer("browser", "page.example", "papote")]);
    t.start.show();
    const first = t.start.ask();
    t.start.show();
    expect(t.start.ask()).toBe(first);
    // A reconnection that reads the same keeps the dialog as the person left it.
    t.ready();
    await t.answerLast([answer("browser", "page.example", "papote")]);
    expect(t.start.ask()).toBe(first);
    expect(t.start.showing()).toBe(true);
  });

  it("reads again on reconnection, and what an earlier connection read does not linger", async () => {
    const t = setup();
    t.ready();
    await t.answerLast([answer("browser", "old.example", "papote")]);
    // Not opened yet (a dialog was in the way): the reconnection drops it at once.
    t.ready();
    expect(t.start.ask()).toBeNull();
    await t.answerLast([answer("browser", "new.example", "papote")]);
    expect(t.start.ask()?.grants[0]?.permissions.network).toEqual(["new.example"]);
  });

  it("replaces an open dialog's entries with a new connection's, and closes it when nothing is left", async () => {
    const t = setup();
    t.ready();
    await t.answerLast([answer("browser", "old.example", "papote")]);
    t.start.show();
    const first = t.start.ask();
    t.ready();
    await t.answerLast([answer("browser", "new.example", "papote")]);
    expect(t.start.ask()).not.toBe(first);
    expect(t.start.ask()?.grants[0]?.permissions.network).toEqual(["new.example"]);
    expect(t.start.showing()).toBe(true);
    t.ready();
    await t.answerLast([]);
    expect(t.start.ask()).toBeNull();
    expect(t.start.showing()).toBe(false);
  });

  it("drops a stale answer that comes after a newer read's", async () => {
    const t = setup();
    t.ready();
    t.ready();
    const [older] = t.reads;
    await t.answerLast([answer("files", "f.example", "papote")]);
    older?.resolve([answer("browser", "stale.example", "papote")]);
    await older?.promise;
    await Promise.resolve();
    expect(t.start.ask()?.grants.map((g) => g.plugin)).toEqual(["files"]);
  });

  it("a failed read asks nothing now and is read again at the next connection", async () => {
    const t = setup();
    t.ready();
    await t.failLast(new RpcFailure({ code: codes.disconnected, message: "lost" }));
    expect(t.start.ask()).toBeNull();
    t.ready();
    expect(t.reads).toHaveLength(2);
    await t.answerLast([answer("browser", "page.example", "papote")]);
    expect(t.start.ask()?.grants).toHaveLength(1);
  });

  it("an older server without the method asks nothing, with no error", async () => {
    const t = setup();
    t.ready();
    await t.failLast(new RpcFailure({ code: codes.methodNotFound, message: "unknown method" }));
    expect(t.start.ask()).toBeNull();
    expect(t.start.showing()).toBe(false);
  });

  it("closing dismisses what was left, one entry after another, and nothing granted", async () => {
    const t = setup();
    t.ready();
    await t.answerLast([answer("browser", "page.example", "papote", "notes"), answer("files", "f.example", "papote")]);
    t.start.show();
    const [browserHere, browserNotes, files] = t.start.ask()?.grants ?? [];
    // The person granted Browser in Papote: the other two are left.
    const left = [browserNotes, files].filter((g): g is NewGrant => g !== undefined);
    await t.start.answered(left);
    expect(t.start.showing()).toBe(false);
    expect(t.start.ask()).toBeNull();
    expect(t.dismissed).toEqual(left);
    expect(t.dismissed).not.toContain(browserHere);
    expect(t.overlapped()).toBe(false);
  });

  it("a failed dismissal does not stop the others; the server asks it again at the next connection", async () => {
    const t = setup();
    t.ready();
    await t.answerLast([answer("browser", "page.example", "papote"), answer("files", "f.example", "papote")]);
    t.start.show();
    t.dismissFails.add("browser");
    await t.start.answered(t.start.ask()?.grants ?? []);
    expect(t.dismissed.map((g) => g.plugin)).toEqual(["files"]);
    t.ready();
    await t.answerLast([answer("browser", "page.example", "papote")]);
    expect(t.start.ask()?.grants.map((g) => g.plugin)).toEqual(["browser"]);
  });

  it("a read under way when the person closes is read again once the dismissals are sent", async () => {
    const t = setup();
    t.ready();
    await t.answerLast([answer("browser", "page.example", "papote")]);
    t.start.show();
    t.ready();
    const closing = t.start.answered(t.start.ask()?.grants ?? []);
    // The read asked before the close says what was shown: it must not open it again.
    await t.answerLast([answer("browser", "page.example", "papote")]);
    expect(t.start.ask()).toBeNull();
    await closing;
    expect(t.reads).toHaveLength(3);
    await t.answerLast([answer("files", "f.example", "papote")]);
    expect(t.start.ask()?.grants.map((g) => g.plugin)).toEqual(["files"]);
  });

  it("checks one plugin again without reloading it, and says nothing new when another window granted it", async () => {
    const t = setup();
    const again = t.start.recheck("browser");
    await t.answerLast([answer("files", "f.example", "papote")]);
    await expect(again).resolves.toEqual({ plugin: "browser", version: "", ungranted: [], heldBack: [] });
    const still = t.start.recheck("files");
    await t.answerLast([answer("files", "f.example", "papote")]);
    expect((await still).ungranted).toHaveLength(1);
  });

  it("stops listening when stopped", () => {
    const t = setup();
    expect(t.readyHandler()).not.toBeNull();
    t.start.stop();
    expect(t.readyHandler()).toBeNull();
  });
});
