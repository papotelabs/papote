// The manifest's words as the shell draws them: a setting's description is inline Markdown
// (shell/src/ui/settings/SettingRow.tsx), so a glob's `*` or `**` outside a code span turns into
// bold or italics and is lost (QA: the help of Folded files in a review).

import { describe, expect, it } from "vitest";
import manifest from "../plugin.json" with { type: "json" };

/** What is left of `text` to be read as Markdown: its code spans taken out. */
const outsideCode = (text: string): string => text.replaceAll(/`[^`]*`/g, "");

/** A run of `*`, `_` or `~` that inline Markdown would take as emphasis or strike. */
const EMPHASIS = /\*\*|__|~~|(^|\s)[*_]\S|\S[*_](\s|$|[.,;:)])/;

describe("the settings' descriptions", () => {
  const settings = Object.entries(manifest.settings as Record<string, { description?: string }>);

  it.each(settings)("%s keeps its characters: emphasis marks stand in code spans", (_key, schema) => {
    expect(outsideCode(schema.description ?? "")).not.toMatch(EMPHASIS);
  });

  it("writes the globs of Folded files in a review as code", () => {
    const text = manifest.settings.reviewFold.description;
    expect(text).toContain("`**/Cargo.lock`");
    expect(text).toContain("`dist/**`");
  });

  it("catches a glob written bare", () => {
    expect(outsideCode("(**/Cargo.lock is that file, dist/** everything)")).toMatch(EMPHASIS);
    expect(outsideCode("a `*` stays inside one name")).not.toMatch(EMPHASIS);
  });
});
