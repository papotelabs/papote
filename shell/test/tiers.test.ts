// Settings › Providers & models › Tiers: the card's state through its two calls (stale answers, busy,
// failures, the Agents page told) and the readings of a `TiersView`.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ProviderTiers } from "@bindings/ProviderTiers";
import type { TierRow } from "@bindings/TierRow";
import type { TiersView } from "@bindings/TiersView";
import { describe, expect, it } from "vitest";
import { createTiersPage, savedIsGone, tierChoices, tierNote, type TiersDeps } from "../src/state/tiers";

const row = (over: Partial<TierRow> & Pick<TierRow, "tier">): TierRow => ({ model: null, saved: null, suggested: null, standsIn: null, ...over });
const provider = (tiers: TierRow[], over: Partial<ProviderTiers> = {}): ProviderTiers => ({
  provider: "anthropic", label: "Anthropic API", tiers, noneMapped: false, ...over,
});
const options = (ids: [string, string][]): ChoiceOptions => ({
  providers: [{ id: "anthropic", label: "Anthropic API", models: ids.map(([id, label]) => ({ id, label, takesEffort: true, takesImages: true, defaultEffort: null })) }],
} as unknown as ChoiceOptions);
const OPTIONS = options([["claude-sonnet-5-5", "Sonnet 5.5"], ["claude-opus-5", "Opus 5"]]);

describe("tier readings", () => {
  it("offers the default first, with its model's name, then the provider's models", () => {
    const r = row({ tier: "balanced", model: "claude-sonnet-5-5", suggested: "claude-sonnet-5-5" });
    expect(tierChoices(OPTIONS, provider([r]), r)).toEqual([
      { value: "", label: "Default: Sonnet 5.5" },
      { value: "claude-sonnet-5-5", label: "Sonnet 5.5" },
      { value: "claude-opus-5", label: "Opus 5" },
    ]);
  });

  it("says there is no default when none exists", () => {
    const r = row({ tier: "fast" });
    expect(tierChoices(OPTIONS, provider([r]), r)[0]?.label).toBe("Default: none");
  });

  it("keeps a saved model the provider no longer offers, marked", () => {
    const r = row({ tier: "best", saved: "claude-opus-4", model: "claude-opus-5", suggested: "claude-opus-5" });
    const list = tierChoices(OPTIONS, provider([r]), r);
    expect(list.at(-1)).toEqual({ value: "claude-opus-4", label: "claude-opus-4 (not offered now)" });
    expect(savedIsGone(OPTIONS, "anthropic", r)).toBe(true);
    expect(tierNote(OPTIONS, provider([r]), r)).toBe("Your choice, claude-opus-4, is not offered now: the default runs.");
  });

  it("names whose choice runs, or what stands in", () => {
    const p = provider([]);
    expect(tierNote(OPTIONS, p, row({ tier: "balanced", model: "claude-sonnet-5-5" }))).toBe("Papote's default");
    expect(tierNote(OPTIONS, p, row({ tier: "balanced", model: "claude-opus-5", saved: "claude-opus-5" }))).toBe("your choice");
    expect(tierNote(OPTIONS, p, row({ tier: "balanced", standsIn: "best" }))).toBe("no model mapped: uses Best");
    expect(tierNote(OPTIONS, p, row({ tier: "balanced" }))).toBe("no model mapped");
  });

  it("does not call a saved model gone while the options are unknown", () => {
    expect(savedIsGone(null, "anthropic", row({ tier: "fast", saved: "x" }))).toBe(false);
  });
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}
const settle = () => new Promise((r) => setTimeout(r, 0));
const view = (model: string | null): TiersView => ({ providers: [provider([row({ tier: "fast", model, saved: model })])] });

function fakeDeps() {
  const lists: ReturnType<typeof deferred<TiersView>>[] = [];
  const sets: { args: [string, string, string | null]; answer: ReturnType<typeof deferred<TiersView>> }[] = [];
  let changed = 0;
  const deps: TiersDeps = {
    list: () => { const d = deferred<TiersView>(); lists.push(d); return d.promise; },
    setTier: (p, t, m) => { const answer = deferred<TiersView>(); sets.push({ args: [p, t, m], answer }); return answer.promise; },
    changed: () => { changed++; },
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
  };
  return { deps, lists, sets, changed: () => changed };
}

describe("createTiersPage", () => {
  it("loads, then shows the view; an error with no view is kept", async () => {
    const f = fakeDeps();
    const page = createTiersPage(f.deps);
    page.load();
    expect(page.state.status).toBe("loading");
    f.lists[0]?.resolve(view("a"));
    await settle();
    expect(page.state.status).toBe("ready");
    page.load();
    f.lists[1]?.reject(new Error("down"));
    await settle();
    expect(page.state.error).toBe("down");
    expect(page.state.view).not.toBeNull();
  });

  it("saves a tier: busy while it runs, the answer replaces the view, the Agents page is told", async () => {
    const f = fakeDeps();
    const page = createTiersPage(f.deps);
    page.set("anthropic", "fast", "claude-opus-5");
    expect(page.state.busy).toEqual({ provider: "anthropic", tier: "fast" });
    page.set("anthropic", "best", null); // refused while one runs
    expect(f.sets).toHaveLength(1);
    f.sets[0]?.answer.resolve(view("claude-opus-5"));
    await settle();
    expect(page.state.busy).toBeNull();
    expect(page.state.view?.providers[0]?.tiers[0]?.model).toBe("claude-opus-5");
    expect(f.changed()).toBe(1);
  });

  it("sends null to go back to the default, and keeps a refusal in place", async () => {
    const f = fakeDeps();
    const page = createTiersPage(f.deps);
    page.set("anthropic", "best", null);
    expect(f.sets[0]?.args).toEqual(["anthropic", "best", null]);
    f.sets[0]?.answer.reject(new Error("model not offered"));
    await settle();
    expect(page.state.actionError).toEqual({ provider: "anthropic", tier: "best", message: "model not offered" });
    expect(page.state.busy).toBeNull();
    expect(f.changed()).toBe(0);
  });

  it("ignores a list answer older than a change", async () => {
    const f = fakeDeps();
    const page = createTiersPage(f.deps);
    page.load();
    page.set("anthropic", "fast", "m");
    f.sets[0]?.answer.resolve(view("new"));
    await settle();
    f.lists[0]?.resolve(view("old"));
    await settle();
    expect(page.state.view?.providers[0]?.tiers[0]?.model).toBe("new");
  });
});
