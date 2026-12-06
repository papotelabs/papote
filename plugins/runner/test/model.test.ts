// The Runner tab's reading of the backend's `scripts` answer (views/model.ts), its form's
// arguments (views/form.ts), its whole-tab states (views/layout.ts) and its words (views/strings.ts).

import { describe, expect, it } from "vitest";
import { draftOf, saveArgs } from "../views/form.ts";
import { isNoFolder, layoutOf } from "../views/layout.ts";
import { asListing, changes, commandText, pickOf, pollDelay, shownOf, type Listing } from "../views/model.ts";
import { strings } from "../views/strings.ts";

const w = strings("en");
const path = ".papote/runner/runner.json";

function run(script: string, state: string, extra: Record<string, unknown> = {}) {
  return { id: `x_${script}`, script, owner: { kind: "person" }, state, pid: 42, startedAt: 1_000, logBytes: 0, dropped: 0, ...extra };
}

function answer(scripts: unknown[], runs: unknown[] = []): unknown {
  return { file: { state: "read", version: "v1", path, problem: null }, scripts, runs };
}

const dev = { name: "dev", command: "pnpm dev", line: "pnpm dev", program: "pnpm", args: ["dev"], cwd: "web", env: { VITE_API: "http://localhost:8080" }, digest: "d1", approval: "allowed", run: null };

function listing(v: unknown): Listing {
  const l = asListing(v);
  if (!l) throw new Error("not a listing");
  return l;
}

describe("the listing", () => {
  it("checks the answer's shape before drawing", () => {
    for (const bad of [null, 3, {}, { file: {}, scripts: [] }, { file: { state: "read", path }, scripts: {} }, { file: { state: "odd", path }, scripts: [] }]) {
      expect(asListing(bad)).toBeNull();
    }
    expect(listing(answer([dev])).scripts).toHaveLength(1);
  });

  it("drops entries and runs it cannot read, keeps an invalid entry with its problem", () => {
    const l = listing(answer([dev, 7, { name: "x" }, { name: "bad", raw: { name: "bad", command: "" }, approval: "invalid", problem: "the command is empty", run: null }], [run("dev", "running"), { id: 3 }]));
    expect(l.scripts.map((e) => e.name)).toEqual(["dev", "bad"]);
    expect(l.scripts[1]).toMatchObject({ valid: false, problem: "the command is empty" });
    expect(l.runs).toHaveLength(1);
  });

  it("says each script's state: needs-ok, invalid, a live or last run, or never run", () => {
    const l = listing(answer([
      dev,
      { ...dev, name: "api", run: run("api", "running") },
      { ...dev, name: "build", run: run("build", "failed", { exitCode: 1, endedAt: 2_000 }) },
      { ...dev, name: "sb", approval: "needs-ok", allowed: null },
      { name: "bad", raw: {}, approval: "invalid", problem: "p", run: null },
    ]));
    expect(l.scripts.map(shownOf)).toEqual(["never", "running", "failed", "needs-ok", "invalid"]);
  });

  it("reads again soon only while a run is live", () => {
    expect(pollDelay(listing(answer([dev])))).toBe(30_000);
    expect(pollDelay(listing(answer([{ ...dev, run: run("dev", "stopping") }])))).toBe(2000);
    expect(pollDelay(null)).toBe(30_000);
  });
});

describe("a command's text", () => {
  it("is the line, or the program and its arguments with spaces quoted", () => {
    expect(commandText("  pnpm dev ")).toBe("pnpm dev");
    expect(commandText({ program: "node", args: ["-e", "console.log(1)", "a b", ""] })).toBe('node -e console.log(1) "a b" ""');
    expect(commandText(null)).toBe("");
  });
});

describe("the old and new lines of a changed script", () => {
  it("shows each changed field as its old line then its new one, the rest once", () => {
    const before = { line: "pnpm lint", cwd: "web", env: [] as [string, string][] };
    const after = { line: "node scripts/lint-all.mjs --fix", cwd: "web", env: [["NODE_OPTIONS", "--max-old-space-size=4096"]] as [string, string][] };
    expect(changes(before, after)).toEqual([
      { kind: "removed", field: "command", value: "pnpm lint" },
      { kind: "added", field: "command", value: "node scripts/lint-all.mjs --fix" },
      { kind: "same", field: "folder", value: "web" },
      { kind: "added", field: "env", value: "NODE_OPTIONS=--max-old-space-size=4096" },
    ]);
  });

  it("reads the approved script's command from either spelling", () => {
    const l = listing(answer([{ ...dev, approval: "needs-ok", allowed: { name: "dev", command: { program: "pnpm", args: ["start"] }, cwd: "web" } }]));
    const e = l.scripts[0];
    expect(e?.valid && e.allowed).toEqual({ line: "pnpm start", cwd: "web", env: [] });
  });
});

describe("the address", () => {
  const l = () => listing(answer([dev, { ...dev, name: "Test" }], [run("dev", "running")]));

  it("selects a script by name, ignoring case, or the script of a run", () => {
    expect(pickOf({ script: "test" }, l())).toEqual({ kind: "script", name: "Test" });
    expect(pickOf({ run: "x_dev" }, l())).toEqual({ kind: "script", name: "dev" });
    expect(pickOf({}, l())).toEqual({ kind: "none" });
  });

  it("says when what it names is not there", () => {
    expect(pickOf({ script: "nope" }, l())).toEqual({ kind: "no-script", name: "nope" });
    expect(pickOf({ run: "x_99" }, l())).toEqual({ kind: "no-run", id: "x_99" });
  });
});

describe("the form's arguments", () => {
  it("sends the trimmed fields, the folder and variables only when given, and the name it replaces", () => {
    const got = saveArgs({ name: " docs ", line: " mkdocs serve ", cwd: "", env: [["", ""], ["A", "1"]] }, "old", w);
    expect(got).toEqual({ ok: true, args: { name: "docs", command: "mkdocs serve", env: { A: "1" }, previous: "old" } });
    expect(saveArgs({ name: "a", line: "b", cwd: " web ", env: [] }, null, w)).toEqual({ ok: true, args: { name: "a", command: "b", cwd: "web" } });
  });

  it("refuses a value without a name and a name written twice", () => {
    expect(saveArgs({ name: "a", line: "b", cwd: "", env: [["", "x"]] }, null, w)).toEqual({ ok: false, error: "A variable has a value but no name." });
    expect(saveArgs({ name: "a", line: "b", cwd: "", env: [["A", "1"], ["A", "2"]] }, null, w)).toEqual({ ok: false, error: "The variable A is written twice." });
  });

  it("starts from the script edited, or from what could be read of an invalid one", () => {
    const l = listing(answer([dev, { name: "bad", raw: { name: "bad", command: "x", cwd: 3 }, approval: "invalid", problem: "p", run: null }]));
    expect(draftOf(l.scripts[0] ?? null)).toEqual({ name: "dev", line: "pnpm dev", cwd: "web", env: [["VITE_API", "http://localhost:8080"]] });
    expect(draftOf(l.scripts[1] ?? null)).toEqual({ name: "bad", line: "x", cwd: "", env: [] });
    expect(draftOf(null)).toEqual({ name: "", line: "", cwd: "", env: [] });
  });
});

describe("the whole-tab states", () => {
  const base = { compact: false, formOpen: false, selected: false };

  it("says the workspace has no folder when the refusal says so, else that the read failed", () => {
    expect(isNoFolder("this workspace has no folder, so it has no scripts to run")).toBe(true);
    expect(layoutOf({ ...base, listing: null, loadError: "set the workspace's folder" }).kind).toBe("no-folder");
    expect(layoutOf({ ...base, listing: null, loadError: "the plugin stopped" }).kind).toBe("failed");
    expect(layoutOf({ ...base, listing: null, loadError: null }).kind).toBe("loading");
  });

  it("is empty with no scripts, and shows the form alone when New script is pressed there", () => {
    const empty = listing({ file: { state: "missing", version: null, path, problem: null }, scripts: [], runs: [] });
    expect(layoutOf({ ...base, listing: empty, loadError: null }).kind).toBe("empty");
    expect(layoutOf({ ...base, listing: empty, loadError: null, formOpen: true })).toEqual({ kind: "split", panes: "detail" });
  });

  it("shows one side at a time at the compact size", () => {
    const l = listing(answer([dev]));
    expect(layoutOf({ ...base, listing: l, loadError: null })).toEqual({ kind: "split", panes: "both" });
    expect(layoutOf({ ...base, listing: l, loadError: null, compact: true })).toEqual({ kind: "split", panes: "list" });
    expect(layoutOf({ ...base, listing: l, loadError: null, compact: true, selected: true })).toEqual({ kind: "split", panes: "detail" });
  });
});

describe("the words", () => {
  it("formats durations in their largest unit and times by the locale", () => {
    expect(w.duration(42_000)).toBe("42 sec");
    expect(w.duration(12 * 60_000)).toBe("12 min");
    expect(w.duration(3 * 3600_000)).toBe("3 hr");
    expect(w.age(42_000)).toBe("under a minute");
    expect(w.age(12 * 60_000)).toBe("12 min");
    const t = new Date(2026, 11, 5, 14, 20).getTime();
    expect(w.when(t, t + 60_000)).toBe(new Intl.DateTimeFormat("en", { timeStyle: "short" }).format(t));
    expect(w.when(t, t + 3 * 86_400_000)).toContain("2026");
  });

  it("falls back to English for a locale without its own words, with the locale's numbers", () => {
    const de = strings("de");
    expect(de.t("newScript")).toBe("New script");
    expect(de.t("meta.pid", { pid: 18244 })).toBe("pid 18.244");
  });
});
