// What a worker view's runtime and a page view's share of their surroundings (plugins/runtimeShared.ts):
// the environment a view starts with, and what a new one changes.

import { describe, expect, it } from "vitest";
import { changedEnvironment, initialEnvironment } from "../src/plugins/runtimeShared";
import type { ViewEnvironment } from "../src/plugins/runtimeTypes";

const env: ViewEnvironment = { size: "regular", theme: { mode: "dark", tokens: { a: "1", b: "2" } }, locale: "fr", worktree: "wt" };

describe("initialEnvironment", () => {
  it("falls back to a regular light English view of the main checkout", () => {
    expect(initialEnvironment({})).toEqual({ size: "regular", theme: { mode: "light", tokens: {} }, locale: "en", worktree: null });
  });

  it("keeps what the setup says", () => {
    expect(initialEnvironment(env)).toEqual(env);
  });
});

describe("changedEnvironment", () => {
  it("answers null when nothing changed, even for a theme whose tokens come in another order", () => {
    expect(changedEnvironment(env, {})).toBeNull();
    expect(changedEnvironment(env, { size: "regular", locale: "fr", worktree: "wt", theme: { mode: "dark", tokens: { b: "2", a: "1" } } })).toBeNull();
  });

  it("answers the new environment, keeping what was not said", () => {
    expect(changedEnvironment(env, { size: "compact" })).toEqual({ ...env, size: "compact" });
    expect(changedEnvironment(env, { locale: "en" })).toEqual({ ...env, locale: "en" });
    const theme = { mode: "light" as const, tokens: {} };
    expect(changedEnvironment(env, { theme })?.theme).toBe(theme);
  });

  it("takes a worktree back to the main checkout with null, and leaves it when undefined", () => {
    expect(changedEnvironment(env, { worktree: null })).toEqual({ ...env, worktree: null });
    expect(changedEnvironment(env, { worktree: undefined })).toBeNull();
  });
});
