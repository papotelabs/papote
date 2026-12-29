// The words of views/strings.ts: every key is drawn somewhere, so a string no view shows (and a
// QA scenario then expects on screen) is not left in the catalogue.

import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const VIEWS = new URL("../views/", import.meta.url);
const source = (name: string) => readFileSync(new URL(name, VIEWS), "utf8");

/** The catalogue's block, and the keys it names. */
const block = /const EN = \{([\s\S]*?)\n\} as const;/u.exec(source("strings.ts"))?.[1] ?? "";
const keys = [...block.matchAll(/^\s*"?([\w.]+)"?:/gmu)].map((m) => m[1] as string);

describe("the Calendar's words", () => {
  it("are all used by a view", () => {
    expect(keys.length).toBeGreaterThan(50);
    const code = readdirSync(VIEWS)
      .filter((f) => f.endsWith(".ts"))
      .map((f) => (f === "strings.ts" ? source(f).replace(block, "") : source(f)))
      .join("\n")
      // A prop's name (`setProp(header, "meta", …)`) is not a use of the word of that name.
      .replace(/setProp\([^,]+,\s*"[\w.]+"/gu, "");
    const unused = keys.filter((key) => !code.includes(`"${key.replace(/\.(one|other)$/u, "")}"`));
    expect(unused).toEqual([]);
  });
});
