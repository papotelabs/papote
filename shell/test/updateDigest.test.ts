import type { UpdateState } from "@bindings/UpdateState";
import { createStore } from "solid-js/store";
import { describe, expect, it } from "vitest";
import {
  digestText,
  papoteItem,
  watchUpdateDigest,
  type UpdateItem,
  type UpdateSource,
} from "../src/state/updateDigest";
import { UpdatesController, type UpdateBridge } from "../src/state/updateClient";
import { SETTINGS, settle, status } from "./updateFakes";

const AVAILABLE: UpdateState = { kind: "available", version: "0.3.0", notes: null, date: null };
const READY: UpdateState = { kind: "ready", version: "0.3.0", notes: null };
const DOWNLOADING: UpdateState = { kind: "downloading", version: "0.3.0", done: 10, total: 100 };
const NEWER: UpdateState = { kind: "available", version: "0.4.0", notes: null, date: null };

/** A store standing for the update store, and every digest the watcher raised. */
function watched(laterVersion: string | null = null) {
  const [source, set] = createStore<UpdateSource>({ status: null, laterVersion });
  const shown: UpdateItem[][] = [];
  const stop = watchUpdateDigest(source, (items) => { shown.push(items); });
  const to = (state: UpdateState) => { set("status", { state }); };
  return { set, to, shown, stop };
}

describe("the digest's text", () => {
  it("names the one update", () => {
    expect(digestText([{ name: "Papote", version: "0.3.0" }])).toBe("Papote 0.3.0 is available");
  });

  it("counts several", () => {
    const items = [{ name: "Papote", version: "0.3.0" }, { name: "Files", version: "1.2.0" }];
    expect(digestText(items)).toBe("2 updates are available");
  });
});

describe("Papote's item", () => {
  it("is offered on available and ready", () => {
    expect(papoteItem({ status: { state: AVAILABLE }, laterVersion: null })).toEqual({ name: "Papote", version: "0.3.0" });
    expect(papoteItem({ status: { state: READY }, laterVersion: null })).toEqual({ name: "Papote", version: "0.3.0" });
  });

  it("is not offered for progress, errors or nothing new", () => {
    const states: UpdateState[] = [
      { kind: "idle" },
      { kind: "checking" },
      DOWNLOADING,
      { kind: "error", message: "The feed could not be reached." },
      { kind: "not-configured", message: "No key." },
    ];
    for (const state of states) expect(papoteItem({ status: { state }, laterVersion: null })).toBeNull();
    expect(papoteItem({ status: null, laterVersion: null })).toBeNull();
  });

  it("is not offered for the version the person said Later to", () => {
    expect(papoteItem({ status: { state: AVAILABLE }, laterVersion: "0.3.0" })).toBeNull();
    expect(papoteItem({ status: { state: NEWER }, laterVersion: "0.3.0" })).toEqual({ name: "Papote", version: "0.4.0" });
  });
});

describe("once per version per run", () => {
  it("raises one toast for a version, whatever the status does after", () => {
    const w = watched();
    w.to({ kind: "checking" });
    expect(w.shown).toEqual([]);
    w.to(AVAILABLE);
    expect(w.shown).toEqual([[{ name: "Papote", version: "0.3.0" }]]);
    // Downloaded, ready, a failed check, the next day's check finding it again: no second toast.
    for (const state of [DOWNLOADING, READY, { kind: "error", message: "x" } as UpdateState, { kind: "checking" } as UpdateState, AVAILABLE]) {
      w.to(state);
    }
    expect(w.shown).toHaveLength(1);
    w.stop();
  });

  it("raises a new toast for a newer version", () => {
    const w = watched();
    w.to(AVAILABLE);
    w.to(NEWER);
    expect(w.shown).toEqual([[{ name: "Papote", version: "0.3.0" }], [{ name: "Papote", version: "0.4.0" }]]);
    w.stop();
  });

  it("raises it when the run starts with the update already ready", () => {
    const w = watched();
    w.to(READY);
    expect(w.shown).toEqual([[{ name: "Papote", version: "0.3.0" }]]);
    w.stop();
  });

  it("raises nothing for check progress or errors", () => {
    const w = watched();
    w.to({ kind: "checking" });
    w.to({ kind: "error", message: "The feed could not be reached." });
    w.to({ kind: "not-configured", message: "No key." });
    w.to({ kind: "idle" });
    expect(w.shown).toEqual([]);
    w.stop();
  });

  it("raises nothing after it is stopped", () => {
    const w = watched();
    w.stop();
    w.to(AVAILABLE);
    expect(w.shown).toEqual([]);
  });
});

describe("Later", () => {
  it("keeps the toast away for that version", () => {
    const w = watched("0.3.0");
    w.to(AVAILABLE);
    w.to(READY);
    expect(w.shown).toEqual([]);
    w.stop();
  });

  it("said before the check answers, keeps it away too", () => {
    const w = watched();
    w.to({ kind: "checking" });
    w.set("laterVersion", "0.3.0");
    w.to(AVAILABLE);
    expect(w.shown).toEqual([]);
    w.stop();
  });

  it("does not keep away a newer version", () => {
    const w = watched("0.3.0");
    w.to(NEWER);
    expect(w.shown).toEqual([[{ name: "Papote", version: "0.4.0" }]]);
    w.stop();
  });
});

describe("with the update store", () => {
  it("raises one toast from the app's status and events", async () => {
    let emit: (payload: unknown) => void = () => {};
    const bridge: UpdateBridge = {
      invoke: <T,>(command: string) =>
        Promise.resolve((command === "update_status" ? status(AVAILABLE, 1) : SETTINGS) as T),
      listen: (_event, handler) => {
        emit = handler;
        return Promise.resolve(() => {});
      },
    };
    const c = new UpdatesController(() => Promise.resolve(bridge));
    const shown: UpdateItem[][] = [];
    const stop = watchUpdateDigest(c.state, (items) => { shown.push(items); });
    await c.start();
    await settle();
    emit(status(DOWNLOADING, 2));
    emit(status(READY, 3));
    expect(shown).toEqual([[{ name: "Papote", version: "0.3.0" }]]);
    stop();
    c.stop();
  });
});
