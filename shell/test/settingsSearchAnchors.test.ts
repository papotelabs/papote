// @vitest-environment jsdom
// Settings' search brings a card found into view by its anchor: each anchor of the index
// (settingsSearchIndex.ts) must be drawn by the page it names. Read from the sources: the page's
// component (categories.ts) and the settings and state modules it reaches by its own imports.

import { describe, expect, it } from "vitest";
import { settingCardAnchors } from "../src/ui/settings/settingsSearchIndex";

/** The settings' and the state's modules, by path (`../src/ui/settings/General.tsx`). */
const SOURCES = import.meta.glob<string>(["../src/ui/settings/**/*.{ts,tsx}", "../src/state/**/*.{ts,tsx}"], { query: "?raw", import: "default", eager: true });
const CATEGORIES = "../src/ui/settings/categories.ts";
const read = (file: string) => SOURCES[file] ?? "";

/** A relative import as a file, when it is one of the settings' or the state's. */
function resolveImport(from: string, spec: string): string | null {
  const parts = from.split("/").slice(0, -1);
  for (const part of spec.split("/")) {
    if (part === "..") parts.pop();
    else if (part !== ".") parts.push(part);
  }
  const base = parts.join("/");
  return [`${base}.tsx`, `${base}.ts`].find((f) => SOURCES[f] !== undefined) ?? null;
}

/** The text of `file` and of every settings or state module it reaches. */
function reached(file: string, seen = new Set<string>()): string {
  if (seen.has(file)) return "";
  seen.add(file);
  const text = read(file);
  const next = [...text.matchAll(/from "(\.{1,2}\/[^"]+)"/g)].map((m) => resolveImport(file, m[1] ?? "")).filter((f): f is string => f !== null);
  return [text, ...next.map((f) => reached(f, seen))].join("\n");
}

/** The component a category of categories.ts draws its page with: the first `page: Name` of its entry. */
function componentOf(categories: string, page: string): string | undefined {
  const key = `"${page}": {`;
  for (let at = categories.indexOf(key); at !== -1; at = categories.indexOf(key, at + 1)) {
    const component = /^[^}]*page: (\w+)/.exec(categories.slice(at + key.length))?.[1];
    if (component !== undefined) return component;
  }
  return undefined;
}

/** Where categories.ts imports `component` from: the first `import { … } from "…"` naming it as a whole word. */
function importOf(categories: string, component: string): string | undefined {
  return [...categories.matchAll(/import \{([^}]*)\} from "([^"]+)"/g)].find((m) => (m[1] ?? "").split(/\W+/).includes(component))?.[2];
}

/** The source drawing a page: its component's file and what it reaches. */
function pageSource(page: string): string {
  const categories = read(CATEGORIES);
  const component = componentOf(categories, page);
  const spec = component === undefined ? undefined : importOf(categories, component);
  const file = spec === undefined ? null : resolveImport(CATEGORIES, spec);
  if (file === null) throw new Error(`no component for ${page}`);
  return reached(file);
}

/** Whether `text` draws an element `anchor` names: its id or data-anchor, a constant set to it, or an Advanced section's heading. */
function draws(text: string, anchor: string): boolean {
  if (text.includes(`id="${anchor}"`) || text.includes(`data-anchor="${anchor}"`) || text.includes(`= "${anchor}";`)) return true;
  const section = /^(.+)-h$/.exec(anchor)?.[1];
  return section !== undefined && text.includes(`AdvancedSection id="${section}"`);
}

describe("the anchors of Settings' search", () => {
  it("each name an element drawn on the page they are listed under", () => {
    const anchors = settingCardAnchors();
    expect(anchors.length).toBeGreaterThan(20);
    const sources = new Map<string, string>();
    const missing = anchors.filter(([page, anchor]) => {
      if (!sources.has(page)) sources.set(page, pageSource(page));
      return !draws(sources.get(page) ?? "", anchor);
    });
    expect(missing).toEqual([]);
  });

  it("aim the settings inside a collapsed Advanced at an element in it, never at the closed section", () => {
    const anchors = new Map(settingCardAnchors().map(([page, anchor]) => [anchor, page]));
    for (const a of ["new-workspaces", "ch-h", "chk-h", "inst-h", "nt-schedule-h", "nt-position-h", "nt-duration-h", "nt-desktop-h", "command-limits"]) expect(anchors.has(a)).toBe(true);
    expect(anchors.has("notifications-advanced")).toBe(false);
  });
});
