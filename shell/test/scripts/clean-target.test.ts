import { mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { cleanTarget, maxGbFromEnv, staleTargetDirs } from "../../scripts/clean-target.mjs";

type SweepJob = { repoDir: string; targetDir: string; args: string[] };

const DAY = 24 * 60 * 60 * 1000;
let repo = "";
let target = "";

/** A folder under target/, its folders' mtimes set `ageMs` back. */
function make(name: string, { tag, ageMs }: { tag: boolean; ageMs: number }): string {
  const dir = join(target, name);
  mkdirSync(join(dir, "debug", "deps"), { recursive: true });
  mkdirSync(join(dir, "debug", ".fingerprint"), { recursive: true });
  writeFileSync(join(dir, "debug", "deps", "libx.rlib"), "x");
  if (tag) writeFileSync(join(dir, "CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55");
  const at = new Date(Date.now() - ageMs);
  for (const sub of ["debug/deps", "debug/.fingerprint", "debug", ""]) utimesSync(join(dir, sub), at, at);
  return dir;
}

beforeEach(() => {
  repo = mkdtempSync(join(tmpdir(), "papote-clean-"));
  target = join(repo, "target");
  mkdirSync(target);
});
afterEach(() => { rmSync(repo, { recursive: true, force: true }); });

describe("clean-target", () => {
  it("picks only old tagged dirs other than debug, release and rust-analyzer", async () => {
    make("agent", { tag: true, ageMs: 3 * DAY });
    make("rust-turn", { tag: true, ageMs: 2 * 60 * 60 * 1000 });
    make("debug", { tag: true, ageMs: 9 * DAY });
    make("rust-analyzer", { tag: true, ageMs: 9 * DAY });
    make("papote-dev-data", { tag: false, ageMs: 9 * DAY });
    writeFileSync(join(target, "agent-tests-log.txt"), "log");
    const stale = await staleTargetDirs(target, Date.now() - DAY);
    expect(stale.map((d) => d.slice(target.length + 1))).toEqual(["agent"]);
  });

  it("counts a fresh inner folder as fresh", async () => {
    const dir = make("agent", { tag: true, ageMs: 3 * DAY });
    const now = new Date();
    utimesSync(join(dir, "debug", ".fingerprint"), now, now);
    expect(await staleTargetDirs(target, Date.now() - DAY)).toEqual([]);
  });

  it("removes stale dirs and keeps the rest", async () => {
    make("agent", { tag: true, ageMs: 3 * DAY });
    make("rust-turn", { tag: true, ageMs: 1000 });
    make("papote-dev-data", { tag: false, ageMs: 9 * DAY });
    make("debug", { tag: false, ageMs: 1000 });
    const lines: string[] = [];
    const jobs: SweepJob[] = [];
    const result = await cleanTarget({
      repoDir: repo, targetDir: target, maxGb: 30,
      buildRunning: () => Promise.resolve(false),
      sweep: (job) => { jobs.push(job); return Promise.resolve("missing"); },
      log: (line) => lines.push(line),
    });
    expect(result).toMatchObject({ removed: ["agent"], failed: [], sweep: "missing", capped: [] });
    expect(existsSync(join(target, "agent"))).toBe(false);
    expect(existsSync(join(target, "rust-turn"))).toBe(true);
    expect(existsSync(join(target, "papote-dev-data"))).toBe(true);
    // cargo-sweep missing: the size cap is not tried.
    expect(jobs.map((job) => job.args)).toEqual([["--time", "7"]]);
    expect(lines).toHaveLength(1);
    expect(lines[0]).toContain("cargo-sweep not installed");
  });

  it("caps the workspace's profiles and each kept tagged folder, never rust-analyzer", async () => {
    make("debug", { tag: false, ageMs: 1000 });
    make("release", { tag: false, ageMs: 1000 });
    make("rust-turn", { tag: true, ageMs: 1000 });
    make("rust-analyzer", { tag: true, ageMs: 1000 });
    make("papote-dev-data", { tag: false, ageMs: 1000 });
    for (const dryRun of [false, true]) {
      make("agent", { tag: true, ageMs: 3 * DAY });
      const jobs: SweepJob[] = [];
      const lines: string[] = [];
      const result = await cleanTarget({
        repoDir: repo, targetDir: target, dryRun, maxGb: 12.5,
        buildRunning: () => Promise.resolve(false),
        sweep: (job) => { jobs.push(job); return Promise.resolve(job.targetDir.endsWith("release") ? "failed" : "ran"); },
        log: (line) => lines.push(line),
      });
      const dry = dryRun ? ["--dry-run"] : [];
      expect(jobs).toEqual([
        { repoDir: repo, targetDir: join(target, "debug"), args: ["--time", "7", ...dry] },
        { repoDir: repo, targetDir: join(target, "debug"), args: ["--maxsize", "12.5GB", ...dry] },
        { repoDir: repo, targetDir: join(target, "release"), args: ["--maxsize", "12.5GB", ...dry] },
        { repoDir: repo, targetDir: join(target, "rust-turn"), args: ["--maxsize", "12.5GB", ...dry] },
      ]);
      expect(result).toMatchObject({ capped: ["debug", "rust-turn"], capFailed: ["release"] });
      expect(lines).toHaveLength(1);
      expect(lines[0]).toContain("target/{debug,rust-turn} at 12.5 GB each");
      expect(lines[0]).toContain("size cap failed on target/{release}");
    }
  });

  it("caps nothing when the cap is off, and says so", async () => {
    make("debug", { tag: false, ageMs: 1000 });
    make("rust-turn", { tag: true, ageMs: 1000 });
    const jobs: SweepJob[] = [];
    const lines: string[] = [];
    await cleanTarget({
      repoDir: repo, targetDir: target, maxGb: null,
      buildRunning: () => Promise.resolve(false),
      sweep: (job) => { jobs.push(job); return Promise.resolve("ran"); },
      log: (line) => lines.push(line),
    });
    expect(jobs.map((job) => job.args[0])).toEqual(["--time"]);
    expect(lines[0]).toContain("no size cap");
  });

  it("reads the cap from PAPOTE_TARGET_MAX_GB", () => {
    expect(maxGbFromEnv(undefined)).toBe(30);
    expect(maxGbFromEnv(" ")).toBe(30);
    expect(maxGbFromEnv("50")).toBe(50);
    expect(maxGbFromEnv("7.5")).toBe(7.5);
    expect(maxGbFromEnv("0")).toBeNull();
    expect(maxGbFromEnv("-3")).toBeNull();
    expect(maxGbFromEnv("lots")).toBeNull();
  });

  it("deletes nothing in a dry run", async () => {
    make("agent", { tag: true, ageMs: 3 * DAY });
    const result = await cleanTarget({
      repoDir: repo, targetDir: target, dryRun: true,
      buildRunning: () => Promise.resolve(false),
      sweep: () => Promise.resolve("ran"),
      log: () => {},
    });
    expect(result).toMatchObject({ removed: ["agent"] });
    expect(existsSync(join(target, "agent"))).toBe(true);
  });

  it("skips everything while a build runs, or when it can't tell", async () => {
    make("agent", { tag: true, ageMs: 3 * DAY });
    for (const running of [true, null]) {
      let swept = false;
      const result = await cleanTarget({
        repoDir: repo, targetDir: target,
        buildRunning: () => Promise.resolve(running),
        sweep: () => { swept = true; return Promise.resolve("ran"); },
        log: () => {},
      });
      expect(result).toHaveProperty("skipped");
      expect(swept).toBe(false);
      expect(existsSync(join(target, "agent"))).toBe(true);
    }
  });
});
