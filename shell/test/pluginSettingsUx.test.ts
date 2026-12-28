// A plugin's settings page, without the DOM: rows in the manifest's order, a list of choices
// drawn as ticks (saved in the schema's order, a stray value of the file kept), the default as
// Reset to default's tooltip words it, a short text's inline Markdown, and the page's head and
// grants helpers (the tab Open goes to, a secret named by its title).

import type { PluginView } from "@bindings/PluginView";
import type { SettingSchema } from "@bindings/SettingSchema";
import { describe, expect, it } from "vitest";
import { inlineMarkdown } from "../src/state/inlineMarkdown";
import { secretIdOf, secretTitleOf, shownTabOf } from "../src/state/pluginPage";
import { choiceTicks, draftOf, fieldKindOf, parseDraft, rowOrder, toggledChoice } from "../src/state/pluginSettings";
import { defaultWords } from "../src/ui/settings/settingDefault";

const kinds: SettingSchema = {
  type: "array",
  title: "Process kinds counted",
  items: { type: "string", oneOf: [{ const: "agent", title: "Agent sessions" }, { const: "lsp", title: "Language servers" }, { const: "other", title: "Other children" }] },
  default: ["agent", "lsp", "other"],
};

describe("the rows' order", () => {
  it("follows the answer's order, keeps only the schema's keys once, and adds any it left out", () => {
    const schema = { b: 1, a: 2, c: 3 };
    expect(rowOrder(["c", "a", "zz", "a"], schema)).toEqual(["c", "a", "b"]);
    expect(rowOrder([], schema)).toEqual(["b", "a", "c"]);
    // An older answer has no `order`.
    expect(rowOrder(undefined, schema)).toEqual(["b", "a", "c"]);
    expect(rowOrder(["constructor"], {})).toEqual([]);
  });
});

describe("a list of choices", () => {
  it("is drawn as ticks, an array of a select's values or of a nested array still not", () => {
    expect(fieldKindOf(kinds)).toBe("choice-list");
    expect(fieldKindOf({ type: "array", items: { type: "integer", enum: [1, 2] } })).toBe("choice-list");
    expect(fieldKindOf({ type: "array", enum: [["a"]] })).toBe("unsupported");
    expect(fieldKindOf({ type: "array", items: { type: "boolean" } })).toBe("unsupported");
  });

  it("ticks the file's values, keeps a stray one, and saves in the schema's order", () => {
    const draft = draftOf("choice-list", ["other", "agent", "gone"]);
    expect(draft).toEqual(['"other"', '"agent"', '"gone"']);
    expect(choiceTicks(kinds, draft as string[])).toEqual([
      { value: '"agent"', label: "Agent sessions", ticked: true, stray: false },
      { value: '"lsp"', label: "Language servers", ticked: false, stray: false },
      { value: '"other"', label: "Other children", ticked: true, stray: false },
      { value: '"gone"', label: '"gone"', ticked: true, stray: true },
    ]);
    expect(parseDraft("choice-list", kinds, draft)).toEqual({ ok: true, value: ["agent", "other", "gone"] });
    expect(draftOf("choice-list", "not a list")).toEqual([]);
  });

  it("ticks and unticks in the schema's order, a stray dropped once unticked", () => {
    const ticked = toggledChoice(kinds, ['"other"'], '"agent"', true);
    expect(ticked).toEqual(['"agent"', '"other"']);
    expect(toggledChoice(kinds, ['"agent"', '"gone"'], '"gone"', false)).toEqual(['"agent"']);
    expect(parseDraft("choice-list", kinds, ["{bad"])).toEqual({ ok: false, error: "Choose one of the options." });
  });
});

describe("the default in words", () => {
  it("says On or Off, an option's title, a number with its unit, a list's titles", () => {
    expect(defaultWords({ type: "boolean", default: true })).toBe("On");
    expect(defaultWords({ type: "boolean", default: false })).toBe("Off");
    expect(defaultWords({ type: "integer", oneOf: [{ const: 2, title: "2 s" }], default: 2 })).toBe("2 s");
    expect(defaultWords({ type: "integer", unit: "min", default: 30 })).toBe("30 min");
    expect(defaultWords({ type: "number", default: 1.5 })).toBe("1.5");
    expect(defaultWords(kinds)).toBe("Agent sessions, Language servers, and Other children");
    expect(defaultWords({ type: "array", items: { type: "string" }, default: ["a", "b"] })).toBe("a and b");
    expect(defaultWords({ type: "string", default: "main" })).toBe("main");
  });

  it("says nothing for no default or an empty one", () => {
    expect(defaultWords({ type: "string" })).toBeNull();
    expect(defaultWords({ type: "string", default: "" })).toBeNull();
    expect(defaultWords({ type: "array", items: { type: "string" }, default: [] })).toBeNull();
  });
});

describe("a short text's inline Markdown", () => {
  it("draws code spans and https links, and leaves bare text and blocks as text", () => {
    expect(inlineMarkdown("Runs `git` as you")).toEqual([{ t: "text", value: "Runs " }, { t: "code", value: "git" }, { t: "text", value: " as you" }]);
    const link = inlineMarkdown("See [the docs](https://papote.dev/docs).");
    expect(link?.some((n) => n.t === "link" && n.href === "https://papote.dev/docs")).toBe(true);
    expect(inlineMarkdown("Plain words, nothing to draw.")).toBeNull();
    expect(inlineMarkdown("- a list\n- of `two`")).toBeNull();
    expect(inlineMarkdown("first `a`\n\nsecond")?.flatMap((n) => (n.t === "text" ? [n.value] : []))).toEqual(["first ", " ", "second"]);
  });

  it("never makes a link of a script or plain http address", () => {
    const nodes = inlineMarkdown("[x](javascript:alert(1)) and [y](http://example.com)") ?? [];
    expect(nodes.some((n) => n.t === "link")).toBe(false);
  });
});

function view(id: string, tabs: string[]): PluginView {
  return { id, name: id, tabs: tabs.map((t) => ({ id: t, title: t })), added: {} } as unknown as PluginView;
}

describe("the page's head and grants", () => {
  it("opens the first tab the strip shows, none when hidden or lent none", () => {
    const snapshot = { plugins: { monitor: view("monitor", ["monitor"]), quiet: view("quiet", []) } };
    expect(shownTabOf(snapshot, "monitor", [])).toBe("monitor");
    expect(shownTabOf(snapshot, "monitor", ["monitor"])).toBeNull();
    expect(shownTabOf(snapshot, "quiet", [])).toBeNull();
    expect(shownTabOf(undefined, "monitor", [])).toBeNull();
  });

  it("names a secret by its title, by id as the grant or the manifest writes it", () => {
    expect(secretIdOf("secret:email/imap1Password", "email")).toBe("imap1Password");
    expect(secretIdOf("secret:imap1Password", "email")).toBe("imap1Password");
    expect(secretIdOf("network:https://x", "email")).toBeNull();
    const titles = { imap1Password: "IMAP server 1: password", blank: " " };
    expect(secretTitleOf("secret:email/imap1Password", "email", titles)).toBe("IMAP server 1: password");
    expect(secretTitleOf("secret:email/blank", "email", titles)).toBeNull();
    expect(secretTitleOf("secret:email/constructor", "email", titles)).toBeNull();
    expect(secretTitleOf("program:git", "email", titles)).toBeNull();
  });
});
