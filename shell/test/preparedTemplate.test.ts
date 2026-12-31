import { describe, expect, it } from "vitest";
import type { PlaceOption } from "../src/state/preparedSettings";
import {
  BLOCKS, FILTERS, envNamesOf, errorLineOf, factSnippets, isSecretName, newSecretNames, papoteNamesOf, papoteSnippets, variablesOf,
} from "../src/state/preparedTemplate";

describe("the names a template spells out", () => {
  it("lists each env and papote name once, in order, and not a lookalike", () => {
    const t = "{{ env.A }} {{ env.B | default('x') }} {{ env.A }} {{ myenv.C }} {{ x.env.D }} {{ papote.branch }} {{ papote.date }}";
    expect(envNamesOf(t)).toEqual(["A", "B"]);
    expect(papoteNamesOf(t)).toEqual(["branch", "date"]);
    expect(envNamesOf("no variables")).toEqual([]);
  });

  it("counts a row's variables, none for a prompt in the old syntax", () => {
    const inputs = [{ name: "a", type: "text" as const }];
    expect(variablesOf({ prompt: "{{ env.A }} {{ papote.file }} {{ papote.date }}", syntax: "jinja", inputs })).toEqual({ env: 1, papote: 2, inputs: 1 });
    expect(variablesOf({ prompt: "{{ env.A }}", syntax: "legacy", inputs: [] })).toEqual({ env: 0, papote: 0, inputs: 0 });
  });
});

describe("secret-looking names", () => {
  it("catches TOKEN, KEY, SECRET and PASSWORD in any case", () => {
    for (const name of ["API_TOKEN", "ssh_key", "MySecret", "DB_PASSWORD", "KEYBOARD"]) expect(isSecretName(name)).toBe(true);
    for (const name of ["GITHUB_USER", "HOME"]) expect(isSecretName(name)).toBe(false);
  });

  it("asks only about those the prompt did not have before", () => {
    expect(newSecretNames("{{ env.API_TOKEN }} {{ env.USER }}", "{{ env.USER }}")).toEqual(["API_TOKEN"]);
    expect(newSecretNames("{{ env.API_TOKEN }}", "{{ env.API_TOKEN }}")).toEqual([]);
  });
});

describe("a template error's line", () => {
  it("reads the line the core names, else none", () => {
    expect(errorLineOf("the template failed, line 12: boom")).toBe(12);
    expect(errorLineOf("Line 3: boom")).toBe(3);
    expect(errorLineOf("the workspace is locked")).toBeNull();
  });
});

describe("the Insert menu's snippets", () => {
  it("offers the Papote variables, blocks and the common filters as written", () => {
    expect(papoteSnippets().map((s) => s.text)).toContain("{{ papote.branch }}");
    expect(BLOCKS.map((b) => b.key)).toEqual(["if", "ifelse", "for", "raw"]);
    expect(FILTERS.map((f) => f.key)).toEqual(["default", "upper", "lower", "trim", "join", "length"]);
  });

  it("lists the facts of the chosen places, those not in every place after the others and marked", () => {
    const place = (facts: string[] | null): PlaceOption => ({ place: "x", label: "x", plugin: null, facts });
    const snippets = factSnippets([place(["message", "role"]), place(["message"]), place(null)]);
    expect(snippets.map((s) => [s.key, s.partial])).toEqual([["workspace", false], ["plugin", false], ["message", false], ["role", true]]);
    expect(factSnippets([]).map((s) => s.key)).toEqual(["workspace", "plugin"]);
  });
});
