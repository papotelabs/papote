// State that is keyed or parsed by text the server or a plugin chooses: plugin ids, conversation
// ids, provider ids and reasons named like Object.prototype members (`constructor`, `__proto__`,
// `toString`), and texts built to make a regex backtrack (a million dots, digits, spaces). A
// lookup must answer what it holds or its default, never a function; a regex must be linear.

import type { ActivityEntry } from "@bindings/ActivityEntry";
import { afterEach, describe, expect, it } from "vitest";
import { grantField } from "../src/state/activity";
import { compareText, lastWhere } from "../src/state/compare";
import { draftOf, setDraft } from "../src/state/drafts";
import { providerDot, providerName } from "../src/state/pame";
import { lastWorkspacePlace } from "../src/state/placeMemory";
import { noteOf } from "../src/state/preparedNotes";
import { bumpInstall, bumpReload, installsOf, reloadsOf } from "../src/state/reloadCount";
import { parseCost, parseSteps } from "../src/state/settingsForm";
import { programRows } from "../src/state/storePage";
import { layoutTools, type Unit } from "../src/state/toolGroups";
import { actionErrorLine, listErrorLine } from "../src/state/providers";
import { tierErrorLine } from "../src/state/tiers";
import { asUpdateStatus } from "../src/state/updates";
import { fieldKindOf, parseDraft } from "../src/state/pluginSettings";
import { errorSentence } from "../src/state/bootController";
import { launchFailureText } from "../src/api/launch";

const NAMES = ["__proto__", "constructor", "prototype", "toString", "valueOf", "hasOwnProperty", "isPrototypeOf", "__defineGetter__"];
const proto = Object.prototype as unknown as Record<string, unknown>;

afterEach(() => {
  Reflect.deleteProperty(proto, "polluted");
});

function timed(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

describe("keyed state, asked for names Object.prototype has", () => {
  it("counts a plugin named like a prototype member from zero, as a number", () => {
    for (const name of NAMES) {
      expect(reloadsOf(name), name).toBe(0);
      expect(installsOf(name), name).toBe(0);
      bumpReload(name);
      bumpReload(name);
      bumpInstall(name);
    }
    for (const name of NAMES.filter((n) => n !== "__proto__")) {
      expect(reloadsOf(name), name).toBe(2);
      expect(installsOf(name), name).toBe(1);
    }
    expect(proto.polluted).toBeUndefined();
    expect(typeof ({} as Record<string, unknown>).toString).toBe("function");
  });

  it("keeps a draft for a conversation named like a prototype member as text, never as a function", () => {
    for (const name of NAMES) {
      expect(typeof draftOf(name), name).toBe("string");
      expect(draftOf(name), name).toBe("");
    }
    for (const name of NAMES.filter((n) => n !== "__proto__")) {
      setDraft(name, `draft of ${name}`);
      expect(draftOf(name), name).toBe(`draft of ${name}`);
    }
    setDraft("__proto__", "x");
    expect(typeof draftOf("__proto__")).toBe("string");
    expect(Object.getPrototypeOf({})).toBe(Object.prototype);
  });

  it("reads no note for a conversation named like a prototype member, and always a list", () => {
    for (const name of NAMES) expect(Array.isArray(noteOf(name)), name).toBe(true);
  });

  it("names a provider like a prototype member as itself, with the neutral dot", () => {
    for (const name of NAMES) {
      expect(typeof providerName(name), name).toBe("string");
      expect(providerDot(name), name).toBe("p-other");
    }
    expect(providerName("constructor")).toBe("Constructor");
    expect(providerName("anthropic")).toBe("Anthropic");
    expect(providerDot("anthropic")).toBe("p-anthropic");
    expect(providerName("")).toBe("");
  });

  it("shows a grant reason named like a prototype member as it is", () => {
    for (const reason of NAMES) {
      const entry = { reason, access: null } as unknown as ActivityEntry;
      expect(grantField(entry), reason).toBe(reason);
    }
    expect(grantField({ reason: "network" } as unknown as ActivityEntry)).toBe("network");
    expect(grantField({ reason: undefined } as unknown as ActivityEntry)).toBe("");
  });

  it("says no place for a workspace slug named like a prototype member", () => {
    for (const name of NAMES) expect(lastWorkspacePlace(name), name).toBeNull();
  });

  it("groups tool calls of replies named like prototype members", () => {
    const units: Unit[] = NAMES.flatMap((message) => [
      { message, block: 0, kind: "call" as const },
      { message, block: 1, kind: "call" as const },
    ]);
    const layout = layoutTools(units);
    expect(layout.groups.size).toBe(1);
    expect([...layout.hidden].sort()).toEqual(NAMES.slice(1).sort());
    expect(layoutTools([{ message: "constructor", block: -1, kind: "call" }, { message: "constructor", block: Number.NaN, kind: "call" }]).groups.size).toBeLessThanOrEqual(1);
  });

  it("turns a setting format named like a prototype member into the plain list control", () => {
    for (const format of NAMES) {
      const schema = { type: "array", items: { type: "string" }, format } as never;
      expect(fieldKindOf(schema), format).toBe("text-list");
    }
    expect(fieldKindOf({ type: "array", items: { type: "string" }, format: "glob" } as never)).toBe("glob-list");
    expect(fieldKindOf({ type: "array", items: { type: "string" }, format: "path" } as never)).toBe("path-list");
  });
});

describe("comparisons and searches", () => {
  it("orders by code unit, as sort wants, and answers 0 only for equal texts", () => {
    expect(compareText("a", "b")).toBe(-1);
    expect(compareText("b", "a")).toBe(1);
    expect(compareText("a", "a")).toBe(0);
    expect(compareText("Z", "a")).toBe(-1);
    expect(compareText("\u{1F600}", "￿")).toBe(-1);
    expect(compareText("", "a")).toBe(-1);
    const sorted = ["b", "__proto__", "a", "constructor", "B"].sort(compareText);
    expect(sorted).toEqual(["B", "__proto__", "a", "b", "constructor"]);
  });

  it("finds the last accepted item, and none in an empty or unaccepted list", () => {
    expect(lastWhere([1, 2, 3, 4], (n) => n % 2 === 1)).toBe(3);
    expect(lastWhere<number>([], () => true)).toBeUndefined();
    expect(lastWhere([1, 2], () => false)).toBeUndefined();
    expect(lastWhere([undefined, 0, ""], () => true)).toBe("");
    expect(timed(() => lastWhere(Array.from({ length: 1_000_000 }, (_, i) => i), (n) => n === 0))).toBeLessThan(500);
  });
});

describe("regexes that backtracked", () => {
  it("cuts the dots at the end of an error line in linear time, however many are inside", () => {
    const hostile = `${".".repeat(1_000_000)}x`;
    expect(timed(() => tierErrorLine("anthropic", "fast", hostile))).toBeLessThan(500);
    expect(timed(() => actionErrorLine({ kind: "detect", message: hostile }))).toBeLessThan(500);
    expect(timed(() => listErrorLine(hostile))).toBeLessThan(500);
    expect(listErrorLine("no luck...")).toContain("no luck");
    expect(listErrorLine("no luck...")).not.toContain("luck...");
    expect(listErrorLine(null)).toBeTypeOf("string");
  });

  it("reads an amount of a million digits followed by a letter in linear time, and refuses it", () => {
    const digits = `${"1".repeat(1_000_000)}x`;
    expect(timed(() => parseCost(digits))).toBeLessThan(500);
    expect(parseCost(digits).ok).toBe(false);
    expect(timed(() => parseCost(`.${"1".repeat(1_000_000)}x`))).toBeLessThan(500);
    expect(timed(() => parseSteps(`-${" ".repeat(1_000_000)}x`))).toBeLessThan(500);
    expect(parseCost("5.").ok).toBe(true);
    expect(parseCost(".5").ok).toBe(true);
    expect(parseCost("5.50").ok).toBe(true);
    expect(parseCost("5..5").ok).toBe(false);
    expect(parseCost("1e5").ok).toBe(false);
    expect(parseCost(".").ok).toBe(false);
    expect(parseSteps("12").ok).toBe(true);
    expect(parseSteps("1".repeat(400)).ok).toBe(false);
  });

  it("reads a program entry whose name is a million characters before a line break in linear time", () => {
    const entry = `${"a".repeat(1_000_000)} >=1\nb`;
    expect(timed(() => programRows({ always: [entry], detect: [] }))).toBeLessThan(500);
    expect(programRows({ always: [entry], detect: [] })[0]?.range).toBeNull();
    expect(programRows({ always: ["node >=18", "git", "  python\t~=3.11  ", ">=1", ""], detect: ["cargo ^1 x"] }).map((r) => [r.program, r.range])).toEqual([
      // Cut where the core's `parse_program` cuts, at the first `<`, `>` or `=` (it refuses `~` in a name).
      ["node", ">=18"], ["git", null], ["python\t~", "=3.11"], [">=1", null], ["", null], ["cargo ^1 x", null],
    ]);
    expect(programRows({ always: ["node   >=18  "], detect: [] })[0]).toMatchObject({ program: "node", range: ">=18", always: true });
  });

  it("flattens a million characters of control, space and bidi in an error text, in linear time", () => {
    const hostile = `${"\u0000 \t\n".repeat(250_000)}x`;
    expect(timed(() => errorSentence(new Error(hostile), "fallback"))).toBeLessThan(500);
    expect(timed(() => launchFailureText(new Error(hostile)))).toBeLessThan(500);
    expect(errorSentence(new Error(hostile), "fallback")).toBe("x.");
    expect(errorSentence(new Error("\u202E boom \u0007"), "fallback")).toBe("\u202E boom.");
    expect(errorSentence({ message: "not an Error" }, "fallback")).toBe("fallback");
    expect(errorSentence("a\u0000b", "fallback")).toBe("a b.");
    expect(launchFailureText({ message: "x".repeat(10_000) }).length).toBeLessThanOrEqual(300);
  });
});

describe("asUpdateStatus: payloads of the wrong shape", () => {
  const base = { version: "1.0.0", channel: "stable", lastChecked: null, seq: 1 };
  const ok = (state: unknown) => asUpdateStatus({ ...base, state });

  it("refuses a state kind named like a prototype member, and one that is not text", () => {
    for (const kind of [...NAMES, 1, null, ["idle"], { toString: "idle" }]) expect(ok({ kind }), JSON.stringify(kind)).toBeNull();
    expect(ok({ kind: "idle" })).not.toBeNull();
  });

  it("refuses a field of the wrong type for the kind, and a total that is missing rather than null", () => {
    expect(ok({ kind: "available", version: "2", notes: null, date: null })).not.toBeNull();
    expect(ok({ kind: "available", version: 2, notes: null, date: null })).toBeNull();
    expect(ok({ kind: "available", version: "2", notes: 5, date: null })).toBeNull();
    expect(ok({ kind: "downloading", version: "2", done: 1, total: null })).not.toBeNull();
    expect(ok({ kind: "downloading", version: "2", done: 1 })).toBeNull();
    expect(ok({ kind: "downloading", version: "2", done: Number.NaN, total: 1 })).toBeNull();
    expect(ok({ kind: "downloading", version: "2", done: 1, total: Number.POSITIVE_INFINITY })).toBeNull();
    expect(ok({ kind: "ready", version: "2", notes: "n" })).not.toBeNull();
    expect(ok({ kind: "error" })).toBeNull();
    expect(ok({ kind: "not-configured", message: "m" })).not.toBeNull();
  });

  it("refuses a status whose seq is not a whole number from zero, or whose channel is unknown", () => {
    for (const seq of [-1, 1.5, Number.NaN, 2 ** 53, "1", null, undefined]) expect(asUpdateStatus({ ...base, seq, state: { kind: "idle" } }), String(seq)).toBeNull();
    expect(asUpdateStatus({ ...base, channel: "constructor", state: { kind: "idle" } })).toBeNull();
    expect(asUpdateStatus({ ...base, lastChecked: "yesterday", state: { kind: "idle" } })).toBeNull();
    for (const value of [null, undefined, 0, "x", [], [base]]) expect(asUpdateStatus(value)).toBeNull();
  });
});

describe("parseDraft: a typed value that is not a number or a choice", () => {
  const number = { type: "number" } as never;
  const integer = { type: "integer" } as never;

  it("refuses text that Number reads as something else than a plain number, and keeps the rest", () => {
    for (const text of ["", " ", "abc", "Infinity", "-Infinity", "NaN", "1e999", "--1", "1,5"]) {
      expect(parseDraft("number", number, text).ok, text).toBe(false);
    }
    expect(parseDraft("number", number, " 1.5 ")).toEqual({ ok: true, value: 1.5 });
    expect(parseDraft("number", integer, "1.5").ok).toBe(false);
    expect(parseDraft("number", integer, "7")).toEqual({ ok: true, value: 7 });
    expect(parseDraft("number", number, true).ok).toBe(false);
  });

  it("parses a choice as JSON and refuses what is not, never evaluating it", () => {
    expect(parseDraft("select", number, '"a"')).toEqual({ ok: true, value: "a" });
    expect(parseDraft("select", number, "{ not json").ok).toBe(false);
    expect(parseDraft("select", number, "").ok).toBe(false);
    const parsed = parseDraft("select", number, '{"__proto__":{"polluted":1}}');
    expect(parsed.ok).toBe(true);
    expect(proto.polluted).toBeUndefined();
  });
});
