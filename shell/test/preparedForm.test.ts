import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { describe, expect, it } from "vitest";
import {
  checkForm, checkKey, choiceOf, draftOf, draftPresetOf, editOf, formKey, formOf, promptError, sampleFacts, secretNames, secretsToConfirm, sharedFacts,
  withProvider, type PresetForm,
} from "../src/state/preparedForm";
import { exampleForm } from "../src/state/preparedExample";
import { inputFormOf, newInput } from "../src/state/preparedInputs";
import type { PlaceOption } from "../src/state/preparedSettings";
import { presetFixture as preset, usesFixture } from "./preparedFixtures";

const options: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }, { name: "reviewer", label: "Reviewer" }] as ChoiceOptions["agents"],
  providers: [{ id: "anthropic", label: "Anthropic", models: [{ id: "opus", label: "Opus" }, { id: "haiku", label: "Haiku" }] }] as unknown as ChoiceOptions["providers"],
};

const form = (over: Partial<PresetForm> = {}): PresetForm => ({ ...formOf(null), title: "Mine", prompt: "Plan {{ fact.workspace }}", ...over });
const option = (place: string, facts: string[] | null): PlaceOption => ({ place, label: place.toUpperCase(), plugin: null, facts });

describe("the form", () => {
  it("opens a preset's places and inputs, a new one at Start", () => {
    expect(formOf(null).places).toEqual(["start"]);
    expect(formOf(null, ["new-menu"]).places).toEqual(["new-menu"]);
    const f = formOf(preset("files.a", { places: ["tab:Git/title"], inputs: [{ name: "t", type: "text", default: "x" }] }));
    expect(f.places).toEqual(["tab:git/title"]);
    expect(f.inputs[0]).toMatchObject({ name: "t", type: "text", defaultText: "x" });
  });

  it("tells a changed form from the one opened, places and inputs counted, the editor's keys not", () => {
    const opened = formOf(preset("own.1", { inputs: [{ name: "t", type: "text" }] }));
    const again = formOf(preset("own.1", { inputs: [{ name: "t", type: "text" }] }));
    expect(opened.inputs[0]?.key).not.toBe(again.inputs[0]?.key);
    expect(formKey(opened)).toBe(formKey(again));
    expect(formKey({ ...opened, places: [...opened.places, "start"] })).not.toBe(formKey(opened));
    expect(formKey({ ...opened, inputs: [...opened.inputs, newInput(opened.inputs)] })).not.toBe(formKey(opened));
  });
});

describe("the form's checks", () => {
  const initial = form();
  const ctx = { options, initial };

  it("refuses an empty or long title, no place or too many, an empty or long template", () => {
    expect(checkForm(form({ title: "  " }), ctx).title).toBe("Give it a name.");
    expect(checkForm(form({ title: "x".repeat(121) }), ctx).title).toBeDefined();
    expect(checkForm(form({ places: [] }), ctx).places).toBe("Choose where it shows.");
    expect(checkForm(form({ places: Array.from({ length: 9 }, (_, i) => `p${i}`) }), ctx).places).toBe("At most 8 places.");
    expect(checkForm(form({ prompt: " " }), ctx).prompt).toBe("Write the prompt.");
    expect(promptError("x".repeat(10_001))).toContain("10,001");
    // The template's own faults are the core's: the shell parses none.
    expect(checkForm(form({ prompt: "{% if x %} {{ unclosed" }), ctx)).toEqual({});
  });

  it("refuses an agent, provider or model the workspace lacks, unless kept as saved", () => {
    expect(checkForm(form({ agent: "ghost" }), ctx).agent).toBeDefined();
    expect(checkForm(form({ provider: "openai" }), ctx).provider).toBeDefined();
    expect(checkForm(form({ provider: "anthropic", model: "gpt" }), ctx).model).toBeDefined();
    expect(checkForm(form({ agent: "ghost" }), { ...ctx, initial: form({ agent: "ghost" }) })).toEqual({});
    expect(checkForm(form({ agent: "ghost" }), { ...ctx, options: null })).toEqual({});
  });

  it("drops the model when the new provider does not offer it", () => {
    expect(withProvider(form({ provider: "anthropic", model: "opus" }), "", options).model).toBe("");
    expect(withProvider(form({ provider: "x", model: "opus" }), "anthropic", options).model).toBe("opus");
  });

  it("builds the setup from the fields set; a model only with its provider", () => {
    expect(choiceOf(form())).toEqual({});
    expect(choiceOf(form({ agent: "reviewer", model: "opus", effort: "high" }))).toEqual({ agent: "reviewer", effort: "high" });
    expect(choiceOf(form({ provider: "anthropic", model: "opus" }))).toEqual({ provider: "anthropic", model: "opus" });
  });
});

describe("the edits", () => {
  it("adds a new own preset whole, with its places, inputs and the jinja marker, never `place`", () => {
    const ticket = inputFormOf({ name: "ticket", type: "text", required: true });
    expect(editOf(null, form({ places: ["new-menu", "start"], agent: "reviewer", inputs: [ticket] }))).toEqual({
      preset: {
        title: "Mine", prompt: "Plan {{ fact.workspace }}", syntax: "jinja", places: ["new-menu", "start"],
        inputs: [{ name: "ticket", type: "text", required: true }], choice: { agent: "reviewer" },
      },
    });
  });

  it("replaces an own preset whole, keeping hidden and order", () => {
    const own = preset("own.2", { places: ["start"], hidden: true, order: 3, choice: { agent: "reviewer" } });
    expect(editOf(own, { ...formOf(own), title: "Renamed", agent: "" })).toEqual({
      id: "own.2",
      preset: { title: "Renamed", prompt: "Look at {{ fact.path }}", syntax: "jinja", inputs: [], places: ["start"], hidden: true, order: 3, choice: {} },
    });
  });

  it("sends a plugin preset's every field, never its places; a setup with nothing set left out when it had none", () => {
    const shipped = preset("files.explain", { icon: "search" });
    expect(editOf(shipped, { ...formOf(shipped), prompt: "Explain {{ fact.path }}" })).toEqual({
      id: "files.explain", preset: { title: "explain", prompt: "Explain {{ fact.path }}", syntax: "jinja", inputs: [], icon: "search" },
    });
  });

  it("keeps a legacy template the core could not convert as legacy while it is unchanged", () => {
    const old = preset("files.big", { syntax: "legacy", prompt: "Look at {path}" });
    expect(draftOf(old, formOf(old)).syntax).toBe("legacy");
    expect(draftOf(old, { ...formOf(old), prompt: "Look at {{ fact.path }}" }).syntax).toBe("jinja");
  });

  it("keys the check on the template, its places and inputs: not on the title or the setup", () => {
    const f = form();
    expect(checkKey(null, f)).toBe(checkKey(null, { ...f, title: "Other", agent: "reviewer" }));
    expect(checkKey(null, f)).not.toBe(checkKey(null, { ...f, places: ["new-menu"] }));
    // A plugin's places are its manifest's: they do not change its check.
    const shipped = preset("files.x");
    expect(checkKey(shipped, formOf(shipped))).toBe(checkKey(shipped, { ...formOf(shipped), places: ["start"] }));
  });
});

describe("places' facts and samples", () => {
  it("says which facts every place chosen gives, which only some do, and which places are unknown", () => {
    const shared = sharedFacts([option("start", []), option("conversation/message", ["message", "role"]), option("files.row", null)]);
    expect(shared.common).toEqual(["workspace", "plugin"]);
    expect(shared.partial.map((p) => [p.fact, p.places.map((o) => o.place)])).toEqual([["message", ["conversation/message"]], ["role", ["conversation/message"]]]);
    expect(shared.unknown.map((o) => o.place)).toEqual(["files.row"]);
    expect(sharedFacts([option("a", ["path"]), option("b", ["path"])]).common).toEqual(["workspace", "plugin", "path"]);
  });

  it("gives Test start the place's facts as samples, or the template's when the place's are unknown", () => {
    expect(sampleFacts(option("conversation/message", ["message"]), ["role"])).toEqual({ message: "‹message›" });
    expect(sampleFacts(option("files.row", null), ["path", "workspace"])).toEqual({ path: "‹path›" });
  });

  it("builds the preset Test start shows, new or stored, from the form", () => {
    const uses = usesFixture({ env: ["X"] });
    const fresh = draftPresetOf(null, form({ places: ["new-menu"], agent: "reviewer" }), { uses, needs: [] });
    expect(fresh).toMatchObject({ id: "", plugin: "own", title: "Mine", places: ["new-menu"], place: "new-menu", needsDialog: true, choice: { agent: "reviewer" } });
    expect(fresh.uses).toEqual(uses);
    const stored = draftPresetOf(preset("own.4", { choice: { agent: "reviewer" } }), form(), { uses, needs: [] });
    expect(stored.id).toBe("own.4");
    expect(stored.choice).toBeUndefined();
  });

  it("opens the example with an input, in the New menu", () => {
    const ex = exampleForm();
    expect(ex.places).toEqual(["new-menu"]);
    expect(ex.inputs.length).toBeGreaterThan(0);
    expect(ex.prompt).toContain("{{ input.ticket }}");
    expect(checkForm(ex, { options: null, initial: ex })).toEqual({});
  });
});

describe("secret-looking env names", () => {
  it("names TOKEN, KEY, SECRET or PASSWORD in any case", () => {
    expect(secretNames(["GITHUB_TOKEN", "api_key", "MySecret", "DB_PASSWORD", "GITHUB_USER", "MONKEY"])).toEqual(["GITHUB_TOKEN", "api_key", "MySecret", "DB_PASSWORD", "MONKEY"]);
  });

  it("asks again only when a name was not in the saved preset", () => {
    expect(secretsToConfirm(["GITHUB_USER"], [])).toEqual([]);
    expect(secretsToConfirm(["GH_TOKEN", "GITHUB_USER"], [])).toEqual(["GH_TOKEN"]);
    expect(secretsToConfirm(["GH_TOKEN"], ["GH_TOKEN"])).toEqual([]);
    expect(secretsToConfirm(["GH_TOKEN", "API_KEY"], ["GH_TOKEN"])).toEqual(["GH_TOKEN", "API_KEY"]);
  });
});
