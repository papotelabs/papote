// The Runner tab's reading of the backend's `scripts` answer (views/model.ts), its form's
// arguments (views/form.ts), its whole-tab states (views/layout.ts) and its words (views/strings.ts).

import { describe, expect, it } from "vitest";
import { draftOf, saveArgs } from "../views/form.ts";
import { isNoFolder, layoutOf } from "../views/layout.ts";
import { asListing, changes, commandText, pickOf, pollDelay, queryOf, shownOf, visible, warnsOfProject, worktreeLabel, type Listing } from "../views/model.ts";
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

  it("writes a word holding a quote as one JSON string, never as several words", () => {
    expect(commandText({ program: "node", args: ['a" "b'] })).toBe('node "a\\" \\"b"');
  });
});

describe("a text shown before it is allowed", () => {
  it("writes out control, bidi and invisible characters, odd spaces and spaces at the ends", () => {
    expect(visible("pnpm dev")).toBe("pnpm dev");
    expect(visible("a\nb\tc")).toBe("a⟨U+000A⟩b⟨U+0009⟩c");
    expect(visible("gpj.\u{202E}exe\u{2066}")).toBe("gpj.⟨U+202E⟩exe⟨U+2066⟩");
    expect(visible("\u{200B}x\u{FEFF}\u{AD}\u{2028}")).toBe("⟨U+200B⟩x⟨U+FEFF⟩⟨U+00AD⟩⟨U+2028⟩");
    expect(visible("a\u{a0}b")).toBe("a⟨U+00A0⟩b");
    expect(visible(" x  ")).toBe("⟨U+0020⟩x⟨U+0020⟩⟨U+0020⟩");
    expect(visible("  ")).toBe("⟨U+0020⟩⟨U+0020⟩");
    expect(visible("été 日本 🚀")).toBe("été 日本 🚀");
  });
});

describe("the old and new lines of a changed script", () => {
  it("shows each changed field as its old line then its new one, the rest once", () => {
    const before = { line: "pnpm lint", words: null, cwd: "web", env: [] as [string, string][], worktree: false };
    const after = { line: "node scripts/lint-all.mjs --fix", words: null, cwd: "web", env: [["NODE_OPTIONS", "--max-old-space-size=4096"]] as [string, string][], worktree: false };
    expect(changes(before, after)).toEqual([
      { kind: "removed", field: "command", value: "pnpm lint" },
      { kind: "added", field: "command", value: "node scripts/lint-all.mjs --fix" },
      { kind: "same", field: "folder", value: "web" },
      { kind: "added", field: "env", value: "NODE_OPTIONS=--max-old-space-size=4096" },
    ]);
  });

  it("orders the variable names the way localeCompare does", () => {
    const env = (names: string[]) => names.map((n): [string, string] => [n, "1"]);
    const after = { line: "x", words: null, cwd: null, env: env(["b", "Z", "é", "a", "e"]), worktree: false };
    const values = changes({ line: "x", words: null, cwd: null, env: [], worktree: false }, after).filter((c) => c.field === "env").map((c) => c.value.split("=")[0]);
    expect(values).toEqual(["a", "b", "e", "é", "Z"]);
  });

  it("reads the approved script's command from either spelling", () => {
    const l = listing(answer([{ ...dev, approval: "needs-ok", allowed: { name: "dev", command: { program: "pnpm", args: ["start"] }, cwd: "web" } }]));
    const e = l.scripts[0];
    expect(e?.valid && e.allowed).toEqual({ line: "pnpm start", words: ["pnpm", "start"], cwd: "web", env: [], worktree: false });
  });

  it("compares commands by their words, each change with its words", () => {
    const plain = { cwd: null, env: [], worktree: false };
    const same = changes({ line: "pnpm dev", words: ["pnpm", "dev"], ...plain }, { line: "pnpm  dev", words: ["pnpm", "dev"], ...plain });
    expect(same).toEqual([{ kind: "same", field: "command", value: "pnpm  dev", words: ["pnpm", "dev"] }]);
    const quoted = changes({ line: 'node "a b"', words: ["node", "a b"], ...plain }, { line: 'node "a\\" \\"b"', words: ["node", 'a" "b'], ...plain });
    expect(quoted.map((c) => [c.kind, c.words])).toEqual([["removed", ["node", "a b"]], ["added", ["node", 'a" "b']]]);
  });

  it("shows the worktree mark added or taken away, and nothing when neither has it", () => {
    const base = { line: "node x.mjs", words: ["node", "x.mjs"], cwd: null, env: [] as [string, string][] };
    const added = changes({ ...base, worktree: false }, { ...base, worktree: true });
    expect(added.filter((c) => c.field === "worktree")).toEqual([{ kind: "added", field: "worktree", value: "on" }]);
    const removed = changes({ ...base, worktree: true }, { ...base, worktree: false });
    expect(removed.filter((c) => c.field === "worktree")).toEqual([{ kind: "removed", field: "worktree", value: "on" }]);
    expect(changes({ ...base, worktree: true }, { ...base, worktree: true }).filter((c) => c.field === "worktree")).toEqual([{ kind: "same", field: "worktree", value: "on" }]);
    expect(changes({ ...base, worktree: false }, { ...base, worktree: false }).some((c) => c.field === "worktree")).toBe(false);
    // The script as last approved says whether it had the mark.
    const l = listing(answer([{ ...dev, worktree: true, approval: "needs-ok", allowed: { name: "dev", command: "pnpm dev", cwd: "web" } }]));
    const e = l.scripts[0];
    expect(e?.valid && [e.worktree, e.allowed?.worktree]).toEqual([true, false]);
  });
});

describe("runs in agents' worktrees", () => {
  const wt = (id: string, folder: string, state = "running") => ({ ...run("preview", state), id, worktree: folder });

  it("reads a run's worktree and a script's live worktree runs apart from its run", () => {
    const l = listing(answer(
      [{ ...dev, name: "preview", worktree: true, run: run("preview", "succeeded", { endedAt: 2_000 }), worktreeRuns: [wt("x_2", ".papote/work/fix-login"), { id: 9 }] }],
      [wt("x_2", ".papote/work/fix-login"), run("preview", "succeeded")],
    ));
    const e = l.scripts[0];
    expect(e?.valid && e.worktree).toBe(true);
    expect(e?.run?.worktree).toBeNull();
    expect(e?.worktreeRuns.map((r) => [r.id, r.worktree])).toEqual([["x_2", ".papote/work/fix-login"]]);
    expect(e && shownOf(e)).toBe("succeeded");
    expect(l.runs.map((r) => r.worktree)).toEqual([".papote/work/fix-login", null]);
    // A script with no worktree runs, as an older backend answers it, has none.
    expect(listing(answer([dev])).scripts[0]?.worktreeRuns).toEqual([]);
  });

  it("reads again soon while a worktree run is live, and an address names its script", () => {
    const l = listing(answer([{ ...dev, name: "preview", worktreeRuns: [wt("x_2", ".papote/work/a")] }], [wt("x_2", ".papote/work/a")]));
    expect(pollDelay(l)).toBe(2000);
    expect(pickOf({ run: "x_2" }, l)).toEqual({ kind: "script", name: "preview" });
  });

  it("names a worktree by its folder's last name", () => {
    expect(worktreeLabel(".papote/work/fix-login")).toBe("fix-login");
    expect(worktreeLabel("trees\\b\\x\\")).toBe("x");
    expect(worktreeLabel("solo")).toBe("solo");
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
    const got = saveArgs({ name: " docs ", line: " mkdocs serve ", cwd: "", env: [["", ""], ["A", "1"]], worktree: false }, "old", w);
    expect(got).toEqual({ ok: true, args: { name: "docs", command: "mkdocs serve", env: { A: "1" }, previous: "old" } });
    expect(saveArgs({ name: "a", line: "b", cwd: " web ", env: [], worktree: false }, null, w)).toEqual({ ok: true, args: { name: "a", command: "b", cwd: "web" } });
  });

  it("sends the worktree mark only when it is on", () => {
    const got = saveArgs({ name: "preview", line: "node tools/dev/worktree-preview.mjs", cwd: "", env: [], worktree: true }, null, w);
    expect(got).toEqual({ ok: true, args: { name: "preview", command: "node tools/dev/worktree-preview.mjs", worktree: true } });
  });

  it("refuses a value without a name and a name written twice", () => {
    expect(saveArgs({ name: "a", line: "b", cwd: "", env: [["", "x"]], worktree: false }, null, w)).toEqual({ ok: false, error: "A variable has a value but no name." });
    expect(saveArgs({ name: "a", line: "b", cwd: "", env: [["A", "1"], ["A", "2"]], worktree: false }, null, w)).toEqual({ ok: false, error: "The variable A is written twice." });
  });

  it("starts from the script edited, or from what could be read of an invalid one", () => {
    const l = listing(answer([
      dev,
      { name: "bad", raw: { name: "bad", command: "x", cwd: 3, worktree: true }, approval: "invalid", problem: "p", run: null },
      { ...dev, name: "preview", worktree: true },
    ]));
    expect(draftOf(l.scripts[0] ?? null)).toEqual({ name: "dev", line: "pnpm dev", cwd: "web", env: [["VITE_API", "http://localhost:8080"]], worktree: false });
    expect(draftOf(l.scripts[1] ?? null)).toEqual({ name: "bad", line: "x", cwd: "", env: [], worktree: true });
    expect(draftOf(l.scripts[2] ?? null)).toMatchObject({ name: "preview", worktree: true });
    expect(draftOf(null)).toEqual({ name: "", line: "", cwd: "", env: [], worktree: false });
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
    expect(layoutOf({ ...base, listing: empty, loadError: null, formOpen: true })).toEqual({ kind: "split", panes: "form" });
  });

  it("shows one side at a time at the compact size", () => {
    const l = listing(answer([dev]));
    expect(layoutOf({ ...base, listing: l, loadError: null })).toEqual({ kind: "split", panes: "both" });
    // The form goes beside the list when there is room, and takes the page when there is not.
    expect(layoutOf({ ...base, listing: l, loadError: null, formOpen: true })).toEqual({ kind: "split", panes: "both" });
    expect(layoutOf({ ...base, listing: l, loadError: null, formOpen: true, compact: true, selected: true })).toEqual({ kind: "split", panes: "form" });
    expect(layoutOf({ ...base, listing: l, loadError: null, compact: true })).toEqual({ kind: "split", panes: "list" });
    expect(layoutOf({ ...base, listing: l, loadError: null, compact: true, selected: true })).toEqual({ kind: "split", panes: "detail" });
  });
});

describe("the words", () => {
  it("formats durations in their largest unit and times by the locale", () => {
    expect(w.duration(42_000)).toBe("42 sec");
    expect(w.duration(12 * 60_000)).toBe("12 min");
    expect(w.duration(3 * 3600_000)).toBe("3 hr");
    const t = new Date(2026, 11, 5, 14, 20).getTime();
    expect(w.when(t, t + 60_000)).toBe(new Intl.DateTimeFormat("en", { timeStyle: "short" }).format(t));
    expect(w.when(t, t + 30 * 86_400_000)).toContain("2026");
  });

  it("falls back to English for a locale without its own words, with the locale's numbers", () => {
    const de = strings("de");
    expect(de.t("newScript")).toBe("New script");
    expect(de.t("meta.exit", { code: 18244 })).toBe("exit code 18.244");
  });
});

describe("what Allow does not cover", () => {
  const of = (words: string[], env: [string, string][] = []) => warnsOfProject({ words, env });

  it("is said unless the command is a bare program asked only its version or help", () => {
    expect([of(["node", "--version"]), of(["git", "--help"])]).toEqual([false, false]);
    // A path, another argument, more than one, none, or a variable added: said.
    expect([of(["./node", "--version"]), of(["bin\\node", "--help"]), of(["pnpm", "dev"]), of(["node", "--version", "x"]), of(["node"]), of([])]).toEqual([true, true, true, true, true, true]);
    expect(of(["node", "--version"], [["NODE_OPTIONS", "--require ./x.js"]])).toBe(true);
  });

  it("reads a declined line only on a script that still needs the OK", () => {
    const asked = { ...dev, approval: "needs-ok", declined: true };
    expect(listing(answer([asked, { ...dev, name: "b", declined: true }, { ...dev, name: "c", approval: "needs-ok" }])).scripts.map((s) => "declined" in s && s.declined)).toEqual([true, false, false]);
  });

  it("reads an address's query as untrusted", () => {
    expect(queryOf({ query: { script: "dev" } })).toEqual({ script: "dev" });
    expect([queryOf(null), queryOf({ query: "x" }), queryOf({})]).toEqual([{}, {}, {}]);
  });
});
