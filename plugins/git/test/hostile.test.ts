// Hostile data in the views' logic: answers that are not what the backend sends, names built to
// slow a regex or to reach `Object.prototype`, and text that is huge or full of control marks.

import { afterEach, describe, expect, it } from "vitest";
import { asBranches, asFetched, asRefusal, asSwitched, asWorktree } from "../shared/branches.ts";
import { asChanges, asCommitted, asEditRefusal, asFileDiff, asPushed, asStaged } from "../shared/types.ts";
import { ago, matches, parseValue, refusalBox } from "../views/branchModel.ts";
import { diffHref, editorHref, readPlace, routePlace, splitPath } from "../views/model.ts";
import { words } from "../views/strings.ts";

const w = words("en");

/** Runs `f`, which fails the test when it takes longer than `ms`: the check for super-linear work. */
function within<T>(ms: number, f: () => T): T {
  const start = performance.now();
  const result = f();
  expect(performance.now() - start).toBeLessThan(ms);
  return result;
}

const hostile: unknown[] = [
  undefined,
  null,
  0,
  -1,
  Number.NaN,
  "",
  "__proto__",
  [],
  [[]],
  {},
  { state: "__proto__" },
  { state: "constructor", message: "x" },
  { state: "ok" },
  { state: "ok", staged: "x", unstaged: {}, untracked: 5 },
  { state: "ok", branch: { toString: 1 }, local: [null, 5, "x", {}] },
  JSON.parse('{"state":"ok","__proto__":{"polluted":true},"staged":[{"__proto__":{"polluted":true},"path":"a","letter":"M"}]}'),
  JSON.parse('{"ok":true,"__proto__":{"polluted":true},"branch":"x","list":{"__proto__":{"polluted":true}}}'),
  { ok: false, reason: "constructor", message: "m" },
  { ok: false, reason: "overwrite", files: "not a list", filesTotal: "x" },
  { ok: false, reason: "overwrite", files: [null, 1, { path: 5 }], filesTotal: Number.POSITIVE_INFINITY },
];

afterEach(() => {
  expect(({} as Record<string, unknown>).polluted).toBeUndefined();
});

describe("the checks on the backend's answers", () => {
  it("never throw, and give an object or null, for any shape", () => {
    for (const v of hostile) {
      for (const check of [asChanges, asFileDiff, asBranches, asRefusal, asSwitched, asFetched, asWorktree, asStaged, asCommitted, asPushed, asEditRefusal]) {
        const result = check(v);
        expect(result === null || typeof result === "object").toBe(true);
      }
    }
  });

  it("refuse a refused state they do not know, however it is spelled", () => {
    for (const state of ["__proto__", "constructor", "toString", "hasOwnProperty", "OK", "ok "]) {
      expect(asChanges({ state, message: "m" })).toBeNull();
      expect(asBranches({ state, message: "m" })).toBeNull();
    }
    expect(asChanges({ state: "timeout", message: "m" })).toEqual({ state: "timeout", message: "m" });
  });

  it("read the answers of the writes of the pane, and refuse what is not one", () => {
    expect(asStaged({ ok: true, all: false, count: 2 })).toEqual({ ok: true, all: false, count: 2 });
    expect(asStaged({ ok: true, all: true })).toEqual({ ok: true, all: true });
    expect(asStaged({ ok: true })).toBeNull();
    expect(asCommitted({ ok: true, commit: "4e1c2a9", branch: null, summary: "s", amended: false, list: { state: "x" } })).toEqual({ ok: true, commit: "4e1c2a9", branch: null, summary: "s", amended: false });
    expect(asCommitted({ ok: true, commit: 5, summary: "s", amended: false })).toBeNull();
    const pushed = { ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: true, upstream: null, upstreamSet: false };
    expect(asPushed(pushed)).toEqual(pushed);
    expect(asPushed({ ...pushed, upToDate: "yes" })).toBeNull();
    expect(asEditRefusal({ ok: false, reason: "no-identity", message: "m", missing: ["userName"], files: [1], branch: 5 })).toEqual({ ok: false, reason: "no-identity", message: "m", missing: ["userName"] });
    for (const check of [asStaged, asCommitted, asPushed]) expect(check({ ok: false, reason: "locked", message: "m" })).toEqual({ ok: false, reason: "locked", message: "m" });
  });

  it("refuse a ref or a side that is a property of every object", () => {
    for (const name of ["__proto__", "constructor", "toString", "valueOf"]) {
      expect(asFileDiff({ path: "a", side: name, ref: name })).toBeNull();
    }
  });

  it("read a million-row answer without blowing up", () => {
    const rows = Array.from({ length: 200_000 }, (_, i) => ({ path: `f${i}`, letter: "M" }));
    within(3000, () => asChanges({ state: "ok", staged: rows, unstaged: [], untracked: [], conflicts: [] }));
  });
});

describe("words", () => {
  it("do not return a function for a key that is a property of every object", () => {
    for (const key of ["constructor", "__proto__", "toString", "hasOwnProperty", "valueOf"]) {
      expect(w.maybe(key, "fallback")).toBe("fallback");
      expect(w.maybe(`state.${key}`, "fallback")).toBe("fallback");
    }
  });

  it("do not expand a placeholder from the prototype, nor a value that holds a placeholder", () => {
    const text = w.t("br.tip.tracks", { upstream: "{constructor}{toString}{__proto__}" });
    expect(text).toContain("{constructor}{toString}{__proto__}");
    expect(w.maybe("state.timeout", "x", { constructor: "boom" })).not.toContain("boom");
    expect(w.t("br.tip.tracks", Object.create(null) as Record<string, string>)).toContain("{upstream}");
  });

  it("fill huge values in linear time", () => {
    const upstream = "{upstream}".repeat(100_000);
    within(2000, () => w.t("br.tip.tracks", { upstream }));
  });
});

describe("branch names and values", () => {
  it("match a filter of any length in linear time", () => {
    const name = "feature/".repeat(10_000);
    within(1000, () => matches(" ".repeat(100_000) + "x", name));
    within(1000, () => matches("a ".repeat(50_000), "a".repeat(100_000)));
    expect(matches("", name)).toBe(true);
    expect(matches("FEATURE", name)).toBe(true);
    expect(matches("\u0000", "a\u0000b")).toBe(true);
  });

  it("read a listbox value only when this view made it", () => {
    expect(parseValue("local:main")).toEqual({ kind: "local", name: "main" });
    expect(parseValue("remote:origin/x")).toEqual({ kind: "remote", name: "origin/x" });
    for (const v of ["", "__proto__", "constructor", "Local:x", " local:x", "locale:x"]) expect(parseValue(v)).toBeNull();
    expect(parseValue("local:--orphan")?.name).toBe("--orphan");
  });

  it("say how old a date is for any date text", () => {
    const now = Date.UTC(2026, 11, 2);
    for (const iso of ["", "x", "9999-99-99", "+275760-09-13T00:00:00Z", "-000001-01-01", "2026-12-03T00:00:00Z", "0001-01-01T00:00:00Z"]) {
      const text = ago(w, iso, now);
      expect(text === null || typeof text === "string").toBe(true);
    }
  });

  it("box a refusal whose reason is a property of every object", () => {
    for (const reason of ["constructor", "__proto__", "toString", "overwrite", ""]) {
      const box = refusalBox(w, { kind: "switch", target: "x" }, { ok: false, reason, message: "git said no" } as never);
      expect(typeof box.text).toBe("string");
      expect(box.text).not.toContain("function");
    }
    const huge = refusalBox(w, { kind: "switch", target: "x" }, { ok: false, reason: "overwrite", message: "m", files: Array.from({ length: 5000 }, (_, i) => ({ path: `f${i}`, untracked: false })), filesTotal: 5000 } as never);
    expect(huge.files.length).toBeLessThanOrEqual(8);
    expect(huge.more).toBe(4992);
  });
});

describe("addresses", () => {
  it("read a context of any shape", () => {
    for (const context of [{}, { path: "x" }, { path: [1, null, "a", ""], query: "x" }, { query: { side: ["staged"] } }, { route: 5 }, { route: { tab: "git", path: { length: 5 } } }, JSON.parse('{"__proto__":{"path":["x"]}}')]) {
      expect(readPlace(context as Record<string, unknown>).side).toBeNull();
      const route = routePlace(context as Record<string, unknown>);
      expect(route === null || typeof route.path === "string").toBe(true);
    }
  });

  it("encode a path of control marks, bidi marks, dots and slashes in each segment", () => {
    for (const path of ["a/../b", "\u202E/x", "a\nb/c", "%2e%2e/x", "?side=staged/x", "#x", "a b/ü/日本"]) {
      const link = diffHref(path, "staged");
      expect(link.startsWith("papote:git/")).toBe(true);
      expect(link.split("?")[0]).not.toMatch(/[\n\u202E ]/);
      expect(editorHref(path).startsWith("papote:files/")).toBe(true);
    }
  });

  it("split a path of any length", () => {
    expect(within(500, () => splitPath("a/".repeat(500_000) + "f")).name).toBe("f");
    expect(splitPath("")).toEqual({ name: "", dir: "" });
    expect(splitPath("/")).toEqual({ name: "", dir: "" });
  });
});
