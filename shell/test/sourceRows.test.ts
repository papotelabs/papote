// Settings › Marketplace › Advanced › Sources: what a row's State line says in each state, where
// Move sends a source, Advanced's summary, the `plugin.sourcesChanged` notification and the
// sources' refusal read off the wire.

import type { SourceView } from "@bindings/SourceView";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { parseIncoming } from "../src/api/incomingWire";
import { sourceRefusalOf } from "../src/api/sourcesWire";
import { installedFromSource, type MarketItem } from "../src/state/marketplace";
import { currentLocale } from "../src/state/locale";
import { advancedHint, dateText, hasProblem, lastCheckedOf, moveTarget, stateLine } from "../src/state/sourceRows";

import { NOW, source } from "./sourceFixtures";

describe("stateLine", () => {
  it("says when an ok source was checked, with its plugins when known", () => {
    expect(stateLine(source("a"), NOW)).toEqual({ tone: "run", text: "last checked 4 minutes ago" });
    expect(stateLine(source("a", { pluginCount: 133 }), NOW).text).toBe("last checked 4 minutes ago · 133 plugins");
    expect(stateLine(source("a", { pluginCount: 1 }), NOW).text).toBe("last checked 4 minutes ago · 1 plugin");
  });

  // Times and dates in the machine's own locale (`9:12 AM`, `09:12`, `9.12`, `오전 9:12`), so each
  // is expected as a formatter of the test's own writes it (day and short month; the short time of
  // the views' locale), never as a pattern of one locale's digits, nor as the code under test writes it.
  const day = (ms: number): string => new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short" });
  const time = (ms: number): string => new Intl.DateTimeFormat(currentLocale(), { timeStyle: "short" }).format(ms);

  it("gives a folder's ok row the date its copy was made", () => {
    const made = new Date(2026, 9, 14).getTime();
    const line = stateLine(source("x", { kind: "offline-export", since: made }), NOW);
    expect(line.text).toBe(`made on ${day(made)} · last checked 4 minutes ago`);
    expect(dateText(made, NOW)).toBe(day(made));
    expect(day(made)).not.toBe(day(new Date(2026, 9, 15).getTime()));
  });

  it("puts the problems in the failing tone, never calling a refusal unreachable", () => {
    const since = new Date(2026, 10, 25, 9, 12).getTime();
    const unreachable = stateLine(source("u", { state: "unreachable", since }), NOW);
    expect(unreachable.tone).toBe("fail");
    expect(unreachable.text).toBe(`unreachable since ${time(since)} today · last checked 4 minutes ago`);
    expect(time(since)).not.toBe(time(NOW));
    expect(stateLine(source("u", { state: "unreachable" }), NOW).text).toBe("unreachable · last checked 4 minutes ago");
    const expiredAt = new Date(2026, 10, 18).getTime();
    const expired = stateLine(source("e", { state: "expired", since: expiredAt }), NOW);
    expect(expired.text.startsWith(`expired since ${day(expiredAt)}: its publisher has not renewed its signatures`)).toBe(true);
    const refused = stateLine(source("r", { state: "untrusted", message: "the timestamp's signature does not verify" }), NOW);
    expect(refused).toEqual({ tone: "fail", text: "refused: the timestamp's signature does not verify · last checked 4 minutes ago" });
    expect(stateLine(source("r", { state: "untrusted" }), NOW).text).toContain("refused: its signatures do not verify");
  });

  it("shows not configured with the server's words, off, and a source never checked", () => {
    const dev = source("papote", { state: "not-configured", message: "This build has no catalogue address.", lastChecked: null });
    expect(stateLine(dev, NOW)).toEqual({ tone: "stop", text: "not configured: This build has no catalogue address." });
    expect(stateLine(source("o", { state: "off", enabled: false }), NOW)).toEqual({ tone: "stop", text: "off" });
    expect(stateLine(source("o", { state: "off", pluginCount: 128 }), NOW).text).toBe("off · 128 plugins when last read");
    expect(stateLine(source("c", { state: "checking", lastChecked: null }), NOW)).toEqual({ tone: "stop", text: "not checked yet" });
    expect(stateLine(source("c", { state: "checking" }), NOW).text).toBe("checking…");
  });

  it("knows which states are problems", () => {
    expect(["unreachable", "expired", "untrusted"].every((s) => hasProblem(source("a", { state: s as SourceView["state"] })))).toBe(true);
    expect(["ok", "off", "checking", "not-configured"].some((s) => hasProblem(source("a", { state: s as SourceView["state"] })))).toBe(false);
  });
});

describe("moveTarget", () => {
  const list = [source("a"), source("b"), source("c")];

  it("goes before the one above, or two below (last: null)", () => {
    expect(moveTarget(list, "b", "up")).toBe("a");
    expect(moveTarget(list, "a", "down")).toBe("c");
    expect(moveTarget(list, "b", "down")).toBeNull();
  });

  it("stops at the ends, an unknown id and a derived row", () => {
    expect(moveTarget(list, "a", "up")).toBeUndefined();
    expect(moveTarget(list, "c", "down")).toBeUndefined();
    expect(moveTarget(list, "zz", "up")).toBeUndefined();
    const withDerived = [source("d", { derived: true }), source("a"), source("b")];
    expect(moveTarget(withDerived, "a", "up")).toBeUndefined();
    expect(moveTarget(withDerived, "d", "down")).toBeUndefined();
  });
});

describe("advancedHint", () => {
  const updates = { policy: "ask", checkAtStart: true, checkDaily: true } as const;

  it("counts the sources, the problems, the policy and the checks", () => {
    expect(advancedHint([source("a"), source("b")], updates)).toBe("sources (2 saved), update policy (Ask), checks at start and daily");
    expect(advancedHint([source("a", { state: "unreachable" })], { ...updates, policy: "never", checkDaily: false }))
      .toBe("sources (1 saved, 1 with a problem), update policy (Never), checks at start");
  });

  it("never calls a row saved that the command line adds for this run", () => {
    // The shell's own folder row (an older server), then a derived row of the server.
    expect(advancedHint([source("a"), source("b")], updates, 1)).toBe("sources (2 saved, 1 for this run only), update policy (Ask), checks at start and daily");
    expect(advancedHint([source("d", { derived: true, kind: "local-folder" })], null, 0, false)).toBe("sources (1 for this run only)");
    expect(advancedHint([source("d", { derived: true }), source("a"), source("b")], null, 0, false)).toBe("sources (2 saved, 1 for this run only)");
  });

  it("says less while loading", () => {
    expect(advancedHint(null, null)).toBe("sources, update policy, checks");
  });
});

describe("when the sources were checked", () => {
  it("takes the latest check of a source that is on, a folder's read included", () => {
    const early = NOW - 60_000;
    expect(lastCheckedOf([source("a", { lastChecked: early }), source("b", { lastChecked: null })])).toBe(early);
    expect(lastCheckedOf([source("a", { lastChecked: early }), source("b", { lastChecked: NOW })])).toBe(NOW);
    expect(lastCheckedOf([source("o", { state: "off", lastChecked: NOW })])).toBeNull();
    expect(lastCheckedOf([])).toBeNull();
  });
});

describe("the wire", () => {
  it("reads plugin.sourcesChanged", () => {
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "plugin.sourcesChanged", params: {} }))).toEqual({ kind: "plugin-sources-changed" });
  });

  it("reads each refusal, and nothing from another error", () => {
    const refused = (data: unknown) => new RpcFailure({ code: codes.conflict, message: "refused", data });
    expect(sourceRefusalOf(refused({ reason: "built-in", id: "papote" }))).toEqual({ reason: "built-in", id: "papote" });
    expect(sourceRefusalOf(refused({ reason: "name-reserved", name: "Papote" }))).toEqual({ reason: "name-reserved", name: "Papote" });
    expect(sourceRefusalOf(refused({ reason: "badge-needs-confirmation", badge: "Acme" }))).toEqual({ reason: "badge-needs-confirmation", badge: "Acme" });
    expect(sourceRefusalOf(refused({ reason: "bad-name", message: "Too long." }))).toEqual({ reason: "bad-name", message: "Too long." });
    expect(sourceRefusalOf(refused({ reason: "badge-not-allowed", badge: "Mine" }))).toEqual({ reason: "badge-not-allowed", badge: "Mine" });
    expect(sourceRefusalOf(refused({ reason: "root-changed", fingerprint: "ab12" }))).toEqual({ reason: "root-changed", fingerprint: "ab12" });
    expect(sourceRefusalOf(refused({ reason: "unknown-source", id: 3 }))).toBeNull();
    expect(sourceRefusalOf(refused({ reason: "other" }))).toBeNull();
    expect(sourceRefusalOf(new RpcFailure({ code: codes.internal, message: "disk", data: { reason: "built-in", id: "p" } }))).toBeNull();
    expect(sourceRefusalOf(new Error("x"))).toBeNull();
  });
});

describe("installedFromSource", () => {
  const item = (id: string, name: string, sourceId: string | null): MarketItem => ({
    id, name, description: "", version: "1.0.0", category: null, publisher: null, logo: null, keywords: [], source: "local", kind: "found", remote: null,
    origin: sourceId === null
      ? { kind: "local", shadows: null }
      : { kind: "installed", origin: { kind: "source", id: sourceId, keyFingerprint: "ab" }, installedAt: 0, previous: null },
    added: false, state: "idle", error: null, refused: false, requiredBy: [], unusable: [], tab: null,
  });

  it("names the plugins installed from that source, by name", () => {
    const items = [item("git", "Git", "acme"), item("chef", "Chef agent", "acme"), item("files", "Files", "papote"), item("x", "X", null)];
    expect(installedFromSource(items, "acme")).toEqual(["Chef agent", "Git"]);
    expect(installedFromSource(items, "none")).toEqual([]);
  });
});
