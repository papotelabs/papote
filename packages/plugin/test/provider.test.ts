// `@papote/plugin/provider`: the checks of a backend's answers, the pure helpers, the words'
// formats and the ordered reads that every provider plugin's views share.

import { describe, expect, it } from "vitest";
import {
  columnsOf, createReader, createStrings, httpsOnly, inOrder, isIncident, isoMs, isStatusRead, isTextOrMissing, overallLook, overallText,
  refreshMinutesOf, serviceLook, troubled, type Source,
} from "../src/provider/index.js";

const incident = { name: "i", status: "open", impact: "low", url: null, updatedAt: null, latestUpdate: null };
const read = (over: Record<string, unknown> = {}) => ({
  readAt: 1,
  status: { indicator: "none", url: "https://s.example", components: [{ name: "a", status: "operational" }], incidents: [incident], ...over },
});

describe("status read checks", () => {
  it("accepts the common shape and refuses a wrong one", () => {
    expect(isStatusRead(read())).toBe(true);
    expect(isStatusRead(read({ indicator: 3 }))).toBe(false);
    expect(isStatusRead(read({ components: [{ name: "a" }] }))).toBe(false);
    expect(isStatusRead({ readAt: "1", status: read().status })).toBe(false);
    expect(isStatusRead(null)).toBe(false);
  });

  it("runs the plugin's own checks too", () => {
    const checks = { status: (s: Record<string, unknown>) => typeof s.description === "string" };
    expect(isStatusRead(read(), checks)).toBe(false);
    expect(isStatusRead(read({ description: "ok" }), checks)).toBe(true);
    expect(isStatusRead(read({ incidents: [{ ...incident, services: 1 }] }), { incident: (i) => isIncident(i) && Array.isArray((i as { services?: unknown }).services) })).toBe(false);
  });

  it("reads a missing incident link as null only when told", () => {
    const noUrl = { ...incident, url: undefined };
    expect(isIncident(noUrl)).toBe(false);
    expect(isIncident(noUrl, isTextOrMissing)).toBe(true);
  });
});

describe("refreshMinutesOf", () => {
  it("accepts a whole number of minutes in range only", () => {
    expect(refreshMinutesOf({ refreshMinutes: 10 })).toBe(10);
    expect(refreshMinutesOf({ refreshMinutes: 0 })).toBeNull();
    expect(refreshMinutesOf({ refreshMinutes: 61 })).toBeNull();
    expect(refreshMinutesOf({ refreshMinutes: 1.5 })).toBeNull();
    expect(refreshMinutesOf("5")).toBeNull();
  });
});

describe("model helpers", () => {
  it("lists the services that are not operational", () => {
    const bad = { name: "b", status: "outage" };
    expect(troubled([{ name: "a", status: "operational" }, bad])).toEqual([bad]);
  });

  it("keeps https addresses only", () => {
    expect(httpsOnly("https://a.example")).toBe("https://a.example");
    expect(httpsOnly("http://a.example")).toBeNull();
    expect(httpsOnly(null)).toBeNull();
  });

  it("reads an ISO time in ms", () => {
    expect(isoMs("2025-01-01T00:00:00Z")).toBe(Date.UTC(2025, 0, 1));
    expect(isoMs("nope")).toBeNull();
    expect(isoMs(null)).toBeNull();
  });

  it("reads the Dashboard's columns, the fallback (2 unless told) when it says none", () => {
    expect(columnsOf({ columns: 3 })).toBe(3);
    expect(columnsOf({ columns: 9 })).toBe(2);
    expect(columnsOf(undefined)).toBe(2);
    expect(columnsOf({ columns: 1.5 }, 1)).toBe(1);
    expect(columnsOf(null, 1)).toBe(1);
    expect(columnsOf({ columns: 4 }, 1)).toBe(4);
  });

  it("puts the services' and the overall indicator's states on the shared vocabulary", () => {
    expect(serviceLook("operational").state).toBe("succeeded");
    expect(serviceLook("degraded_performance").state).toBe("warning");
    expect(serviceLook("under_maintenance")).toEqual({ state: "idle", icon: "wrench" });
    expect(serviceLook("major_outage").state).toBe("error");
    expect(overallLook("none").state).toBe("succeeded");
    expect(overallLook("minor").state).toBe("warning");
    expect(overallLook("maintenance").icon).toBe("wrench");
    expect(overallLook("critical").state).toBe("error");
  });

  it("says the view's words when nothing is wrong, else the page's own", () => {
    expect(overallText("none", "All Systems Operational", "All fine")).toBe("All fine");
    expect(overallText("minor", "Partially Degraded", "All fine")).toBe("Partially Degraded");
    expect(overallText("major", "", "All fine")).toBe("major");
  });
});

describe("createStrings", () => {
  const EN = { hello: "Hello {name}", "every.one": "every minute", "every.other": "every {count} minutes", "svc.down": "Down", justNow: "just now" } as const;
  type K = keyof typeof EN;
  const make = (separators?: string[]) => createStrings<K, "svc">("en", EN, { en: EN }, separators === undefined ? {} : { separators });

  it("fills names and plurals", () => {
    const s = make();
    expect(s.t("hello", { name: "Ada" })).toBe("Hello Ada");
    expect(s.plural("every", 1)).toBe("every minute");
    expect(s.plural("every", 5)).toBe("every 5 minutes");
  });

  it("words a family by its value, an unknown one with its separators spaced", () => {
    expect(make().word("svc", "down")).toBe("Down");
    expect(make().word("svc", "partial_out-age")).toBe("partial out-age");
    expect(make(["_", "-"]).word("svc", "partial_out-age")).toBe("partial out age");
  });

  it("says how long ago", () => {
    expect(make().ago(1000, 1000)).toBe("just now");
  });
});

describe("reads in order", () => {
  it("drops an answer overtaken by a later read", async () => {
    const taken: string[] = [];
    const take = inOrder<string>((v) => taken.push(v));
    let release: (v: string) => void = () => undefined;
    const slow = new Promise<string>((resolve) => { release = resolve; });
    const first = take(slow);
    await take(Promise.resolve("fresh"));
    release("old");
    await first;
    expect(taken).toEqual(["fresh"]);
  });

  it("reads every source, the CLI left out when asked", async () => {
    const calls: string[] = [];
    const ok = <T>(value: T): Source<T> => ({ state: "ok", value });
    const reader = createReader(
      { cli: (refresh) => { calls.push(`cli ${refresh}`); return Promise.resolve(ok(1)); }, extra: () => { calls.push("extra"); return Promise.resolve(ok(2)); }, status: (fresh) => { calls.push(`status ${fresh}`); return Promise.resolve(ok(3)); } },
      { cli: (v) => calls.push(`got cli ${v.state}`), extra: () => undefined, status: () => undefined },
    );
    await reader.all(true);
    expect(calls).toEqual(expect.arrayContaining(["cli false", "extra", "status true", "got cli ok"]));
    calls.length = 0;
    await reader.all(false, false);
    expect(calls).toEqual(["extra", "status false"]);
    calls.length = 0;
    await reader.cli(true);
    expect(calls).toEqual(["cli true", "got cli ok"]);
  });

  it("reads the CLI and the status alone when the plugin has no more source", async () => {
    const got: string[] = [];
    const reader = createReader(
      { cli: () => Promise.resolve<Source<number>>({ state: "ok", value: 1 }), status: () => Promise.resolve<Source<number>>({ state: "ok", value: 2 }) },
      { cli: (v) => got.push(`cli ${v.state}`), status: (v) => got.push(`status ${v.state}`) },
    );
    await reader.all(false);
    await reader.extra();
    expect([...got].sort()).toEqual(["cli ok", "status ok"]);
  });
});
