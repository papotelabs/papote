// The editor's parser packages share one copy of @lezer/common. Each copy numbers its node props
// from zero, so with two installed (the lockfile once had 1.5.5 for @lezer/highlight and
// @codemirror/language, 1.5.7 for @lezer/markdown and @lezer/lr) a prop of one had the id of a prop
// of the other: lang-markdown's heading level was read as @lezer/highlight's style rule, and
// Markdown lost its highlighting to "tags is not iterable" (test/editorMarkdownHighlight.test.ts
// shows it on the editor). A failure here is fixed in pnpm-lock.yaml, by resolving every
// `@lezer/common` to one version (`pnpm dedupe`).

import { createRequire } from "node:module";
import { dirname } from "node:path";
import { describe, expect, it } from "vitest";

const shell = createRequire(import.meta.url);
/** Where `name` resolves from the package whose file is `from`. */
const from = (file: string, name: string): string => createRequire(file).resolve(name);

describe("the parser packages", () => {
  it("share one copy of @lezer/common", () => {
    const language = shell.resolve("@codemirror/language");
    const markdown = shell.resolve("@codemirror/lang-markdown");
    const copies = new Set([
      from(shell.resolve("@lezer/highlight"), "@lezer/common"),
      from(language, "@lezer/common"),
      from(from(language, "@lezer/lr"), "@lezer/common"),
      from(shell.resolve("@codemirror/lang-javascript"), "@lezer/common"),
      from(markdown, "@lezer/common"),
      from(from(markdown, "@lezer/markdown"), "@lezer/common"),
    ].map((file) => dirname(file)));
    expect([...copies]).toHaveLength(1);
  });
});
