// The shell's places (wiki: Show links, "Keeping the table true"): every place of the core's
// `crates/papote-core/src/places.json` that names an anchor finds it as a quoted literal in
// `shell/src/ui` or `shell/src/state` (a `data-anchor`, an `id`, or the constant holding it), and
// every route makes a `show:` link the shell follows. A renamed or removed anchor fails here
// instead of leaving a dead place. An element drawn only in some state is not seen as such: its
// place's description says when it is there.

import { describe, expect, it } from "vitest";
import placesText from "../../crates/papote-core/src/places.json?raw";
import { parseShow } from "../src/state/showLink";

/** Every `.ts` and `.tsx` of the two folders, as text. */
const SOURCES = import.meta.glob<string>(["../src/ui/**/*.{ts,tsx}", "../src/state/**/*.{ts,tsx}"], { query: "?raw", import: "default", eager: true });

interface Place {
  id: string;
  route: string;
  anchor?: string;
}

/** The table, its fields narrowed: a row that breaks the shape fails the test that reads it. */
function places(): Place[] {
  const raw: unknown = JSON.parse(placesText);
  if (!Array.isArray(raw)) throw new Error("places.json is not a list");
  return raw.map((row: unknown, i): Place => {
    if (typeof row !== "object" || row === null) throw new Error(`place ${i} is not an object`);
    const id: unknown = "id" in row ? row.id : undefined;
    const route: unknown = "route" in row ? row.route : undefined;
    const anchor: unknown = "anchor" in row ? row.anchor : undefined;
    if (typeof id !== "string" || typeof route !== "string") throw new Error(`place ${i} lacks an id or a route`);
    if (anchor !== undefined && typeof anchor !== "string") throw new Error(`place ${id}: anchor is not a string`);
    return anchor === undefined ? { id, route } : { id, route, anchor };
  });
}

const code = Object.values(SOURCES).join("\n");
const table = places();

describe("places.json and the shell", () => {
  it("lists places, and reads the shell's code", () => {
    expect(table.length).toBeGreaterThan(0);
    expect(Object.keys(SOURCES).length).toBeGreaterThan(100);
  });

  it.each(table.filter((p) => p.anchor !== undefined).map((p) => [p.id, p.anchor ?? ""] as const))(
    "%s: its anchor %s is written in the shell",
    (_id, anchor) => {
      const quoted = [`"${anchor}"`, `'${anchor}'`, `\`${anchor}\``];
      expect(quoted.some((q) => code.includes(q))).toBe(true);
    },
  );

  it.each(table.map((p) => [p.id, p] as const))("%s: its link is one the shell follows", (_id, place) => {
    const route = place.route.replaceAll("{ws}", "dev");
    const link = `show:${route}${place.anchor === undefined ? "" : `#${place.anchor}`}`;
    expect(parseShow(link)).toEqual({ route, anchor: place.anchor ?? null });
  });
});
