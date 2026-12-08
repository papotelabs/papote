// The catalogues are English: their plural forms and numbers follow English, whatever the
// system's language (a French system reads 0 as singular and groups 1000 as "1 000").

import { afterEach, describe, expect, it, vi } from "vitest";

describe("catalog under a non-English system", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  it("picks English plural forms and English numbers", async () => {
    const { ListFormat, NumberFormat, PluralRules } = Intl;
    // A system whose default locale is French: a formatter built with no locale takes it.
    vi.stubGlobal("Intl", {
      ...Intl,
      NumberFormat: function (locale?: string) { return new NumberFormat(locale ?? "fr"); },
      PluralRules: function (locale?: string) { return new PluralRules(locale ?? "fr"); },
      ListFormat: function (locale?: string, options?: Intl.ListFormatOptions) { return new ListFormat(locale ?? "fr", options); },
    });
    const { fill, listText, pluralForm, plural } = await import("../src/state/catalog");
    expect(pluralForm(0)).toBe("other");
    expect(listText(["Files", "Git", "Chef"])).toBe("Files, Git, and Chef");
    expect(pluralForm(1)).toBe("one");
    expect(fill("{n} entries", { n: 1000 })).toBe("1,000 entries");
    expect(plural({ "q.one": "{count} question", "q.other": "{count} questions" }, "q", 0)).toBe("0 questions");
  });
});
