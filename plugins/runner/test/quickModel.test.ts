// What the Dashboard panel Quick start reads of its config and of the `scripts` answer
// (views/panel/quickModel.ts): the picks read as untrusted, each picked script's place and what it
// offers, and the picker's choices.

import { describe, expect, it } from "vitest";
import { asListing, type Listing } from "../views/model.ts";
import { MOST_PICKED, itemOf, needsOk, pickable, pickedOf, quickItems, samePicks, scriptHref, toggled } from "../views/panel/quickModel.ts";

const NOW = Date.now();

function script(name: string, more: Record<string, unknown> = {}): Record<string, unknown> {
  return { name, program: "pnpm", args: [name], line: `pnpm ${name}`, digest: `d-${name}`, approval: "allowed", run: null, worktreeRuns: [], ...more };
}

function listingOf(scripts: unknown[]): Listing {
  const l = asListing({ file: { state: "read", version: "1", path: ".papote/runner/runner.json", problem: null }, scripts, runs: [] });
  if (!l) throw new Error("not a listing");
  return l;
}

const running = { id: "x_1", script: "dev", state: "running", pid: 1, startedAt: NOW - 1000, owner: { kind: "person" } };
const listing = listingOf([
  script("dev", { run: running }),
  script("build", { run: { ...running, id: "x_2", script: "build", state: "failed", endedAt: NOW, exitCode: 2 } }),
  script("lint", { approval: "needs-ok" }),
  script("stale", { approval: "needs-ok", run: { ...running, id: "x_3", script: "stale", state: "stopping" } }),
  { name: "broken", approval: "invalid", problem: "no command", raw: {}, run: null, worktreeRuns: [] },
]);

describe("the picks in the panel's config", () => {
  it("keeps names only, trimmed, once each ignoring case, at most a dozen", () => {
    expect(pickedOf({ scripts: ["dev", " Build ", "DEV", 3, null, "", "x".repeat(61), "lint"] })).toEqual(["dev", "Build", "lint"]);
    const many = Array.from({ length: MOST_PICKED + 4 }, (_, i) => `s${i}`);
    expect(pickedOf({ scripts: many })).toEqual(many.slice(0, MOST_PICKED));
  });

  it("reads any other config as no pick", () => {
    for (const c of [undefined, null, "dev", [], { scripts: "dev" }, { other: ["dev"] }]) expect(pickedOf(c)).toEqual([]);
  });
});

describe("a picked script's place", () => {
  it("offers Start to an allowed script that is not running, its name as the file writes it", () => {
    expect(itemOf("BUILD", listing)).toMatchObject({ name: "build", kind: "idle", run: null, restart: false });
  });

  it("offers Stop and Restart while it runs", () => {
    expect(itemOf("dev", listing)).toMatchObject({ kind: "live", run: "x_1", restart: true, stopping: false });
  });

  it("offers Stop alone to a running script that needs the person's OK again, and says it is stopping", () => {
    const item = itemOf("stale", listing);
    expect(item).toMatchObject({ kind: "live", run: "x_3", restart: false, stopping: true });
    expect(needsOk(item)).toBe(true);
  });

  it("sends a script that needs the person's OK, or cannot run, to the Runner tab, never offering Start", () => {
    const lint = itemOf("lint", listing);
    const broken = itemOf("broken", listing);
    expect([lint.kind, broken.kind]).toEqual(["review", "review"]);
    expect([needsOk(lint), needsOk(broken)]).toEqual([true, false]);
  });

  it("says a name the file no longer holds is missing", () => {
    expect(itemOf("gone", listing)).toEqual({ name: "gone", kind: "missing", entry: null, run: null, restart: false, stopping: false });
    expect(needsOk(itemOf("gone", listing))).toBe(false);
  });

  it("keeps the picked order, and opens a script in the Runner tab", () => {
    expect(quickItems(["lint", "dev"], listing).map((i) => i.name)).toEqual(["lint", "dev"]);
    expect(scriptHref("dev server")).toBe("papote:runner?script=dev+server");
  });
});

describe("the picker", () => {
  it("offers the file's scripts, then the picked ones it no longer holds", () => {
    expect(pickable(listing, ["gone", "DEV"])).toEqual(["dev", "build", "lint", "stale", "broken", "gone"]);
    expect(pickable(null, ["gone"])).toEqual(["gone"]);
  });

  it("adds at the end, removes ignoring case, and adds nothing past the most", () => {
    expect(toggled(["dev"], "build", true)).toEqual(["dev", "build"]);
    expect(toggled(["dev", "build"], "DEV", false)).toEqual(["build"]);
    expect(toggled(["dev"], "Dev", true)).toEqual(["dev"]);
    const full = Array.from({ length: MOST_PICKED }, (_, i) => `s${i}`);
    expect(toggled(full, "one more", true)).toEqual(full);
  });

  it("compares picks in order, ignoring case", () => {
    expect(samePicks(["dev", "build"], ["DEV", "build"])).toBe(true);
    expect(samePicks(["dev", "build"], ["build", "dev"])).toBe(false);
    expect(samePicks(["dev"], ["dev", "build"])).toBe(false);
  });
});
