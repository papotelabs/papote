// The answer of the core request `provider.status` in the contract (src/contract.ts): the ts-rs
// types re-exported from `@papote/plugin`, with the shape a key-based provider's plugin passes on to
// its views. Checked by `pnpm typecheck` (expectTypeOf) and by vitest on an answer as the core sends it.

import { describe, expect, expectTypeOf, it } from "vitest";
import type {
  KeyFound,
  ModelPriceUsd,
  ModelsFrom,
  ProviderKey,
  ProviderModel,
  ProviderPluginStatus,
  ProviderProblem,
  Tier,
  TierRow,
} from "../src/index";

const answer = {
  provider: "mistral",
  label: "Mistral",
  state: "available",
  detail: "Key from MISTRAL_API_KEY · 2 models listed",
  problem: null,
  isDefault: false,
  key: { found: "env", variable: "MISTRAL_API_KEY", secret: "apiKey" },
  models: [
    { id: "mistral-large-latest", label: "Mistral Large", price: { input: 2, output: 6 } },
    { id: "mistral-new", label: "mistral-new", price: null },
  ],
  modelsFrom: "api",
  listFailed: null,
  tiers: [
    { tier: "fast", model: "mistral-small-latest", saved: null, suggested: "mistral-small-latest", standsIn: null },
    { tier: "balanced", model: null, saved: null, suggested: null, standsIn: "fast" },
    { tier: "best", model: "mistral-large-latest", saved: "mistral-large-latest", suggested: "mistral-large-latest", standsIn: null },
  ],
  detectedAt: 1765900000000,
} satisfies ProviderPluginStatus;

describe("provider.status's answer", () => {
  it("is exported from @papote/plugin with its key, models and tiers", () => {
    expectTypeOf<ProviderPluginStatus["key"]>().toEqualTypeOf<ProviderKey>();
    expectTypeOf<KeyFound>().toEqualTypeOf<"none" | "env" | "secret" | "locked">();
    expectTypeOf<ProviderKey>().toEqualTypeOf<{ found: KeyFound; variable: string; secret: string }>();
    expectTypeOf<ProviderPluginStatus["models"]>().toEqualTypeOf<ProviderModel[]>();
    expectTypeOf<ProviderModel["price"]>().toEqualTypeOf<ModelPriceUsd | null>();
    expectTypeOf<ModelPriceUsd>().toEqualTypeOf<{ input: number; output: number }>();
    expectTypeOf<ModelsFrom>().toEqualTypeOf<"api" | "built-in">();
    expectTypeOf<ProviderPluginStatus["problem"]>().toEqualTypeOf<ProviderProblem | null>();
    expectTypeOf<ProviderPluginStatus["tiers"]>().toEqualTypeOf<TierRow[]>();
    expectTypeOf<TierRow["standsIn"]>().toEqualTypeOf<Tier | null>();
    expectTypeOf<ProviderPluginStatus["listFailed"]>().toEqualTypeOf<string | null>();
    expectTypeOf<ProviderPluginStatus["detectedAt"]>().toEqualTypeOf<number | null>();
  });

  it("holds where the key was found, never the key", () => {
    expect(Object.keys(answer.key).sort()).toEqual(["found", "secret", "variable"]);
    expect(answer.tiers.map((t) => t.tier)).toEqual(["fast", "balanced", "best"]);
  });
});
