// The forms family of the contract (packages/plugin/src/forms.ts): the entries in COMPONENTS, the
// types a view's nodes and events take, the hint and error text, `truncate`, and the icon catalogue.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { COMMON_ICONS, ICON_CATALOGUE, isCatalogueIcon, type KvEntry } from "../src/forms";
import { LUCIDE_ICON_NAMES } from "../src/lucideNames";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

const NEW_TAGS = ["ui-slider", "ui-range-slider", "ui-number-field", "ui-combobox", "ui-multi-picker", "ui-tag-input", "ui-kv-editor", "ui-icon-picker"] as const;

describe("the forms components", () => {
  it("lists each, drawn from props alone", () => {
    for (const tag of NEW_TAGS) {
      expect(COMPONENTS[tag].children).toBe(false);
      expect(COMPONENTS[tag].props).toContain("label");
      expect(COMPONENTS[tag].props).toContain("hint");
      expect(COMPONENTS[tag].props).toContain("error");
    }
    expect(COMPONENTS["ui-slider"].events).toEqual(["input", "change"]);
    expect(COMPONENTS["ui-range-slider"].events).toEqual(["input", "change"]);
    expect(COMPONENTS["ui-combobox"].events).toEqual(["input", "submit", "change"]);
    expect(COMPONENTS["ui-kv-editor"].events).toEqual(["change"]);
  });

  it("takes them as nodes with their props", () => {
    const v = createView(port);
    const nodes = [
      v.el("ui-slider", { label: "Volume", value: 40, min: 0, max: 100, valueText: "40 %" }),
      v.el("ui-range-slider", { label: "Fade", low: 2, high: 8, max: 10 }),
      v.el("ui-number-field", { label: "Port", value: 8080, min: 1, max: 65535, unit: "tcp", error: "In use" }),
      v.el("ui-combobox", { label: "Folder", value: "a", options: [{ value: "a" }, { value: "b", label: "B" }] }),
      v.el("ui-multi-picker", { label: "Services", value: ["web"], options: [{ value: "web", label: "web" }] }),
      v.el("ui-tag-input", { label: "Tags", value: ["x"], hint: "Enter adds a tag" }),
      v.el("ui-kv-editor", { label: "Environment", entries: [{ name: "A", value: "1" }] }),
      v.el("ui-icon-picker", { label: "Icon", value: "bot", icons: ["bot", "bell"], labels: { bot: "Robot" } }),
    ];
    expect(nodes.map((n) => n.tag)).toEqual([...NEW_TAGS]);
  });

  it("types their events", () => {
    expectTypeOf<ComponentEvents["ui-slider"]["change"]>().toEqualTypeOf<{ value: number }>();
    expectTypeOf<ComponentEvents["ui-range-slider"]["input"]>().toEqualTypeOf<{ low: number; high: number }>();
    expectTypeOf<ComponentEvents["ui-number-field"]["change"]>().toEqualTypeOf<{ value: number | null }>();
    expectTypeOf<ComponentEvents["ui-combobox"]["change"]>().toEqualTypeOf<{ value: string }>();
    expectTypeOf<ComponentEvents["ui-multi-picker"]["change"]>().toEqualTypeOf<{ values: string[] }>();
    expectTypeOf<ComponentEvents["ui-tag-input"]["change"]>().toEqualTypeOf<{ values: string[] }>();
    expectTypeOf<ComponentEvents["ui-kv-editor"]["change"]>().toEqualTypeOf<{ entries: KvEntry[] }>();
    expectTypeOf<ComponentEvents["ui-icon-picker"]["change"]>().toEqualTypeOf<{ value: string }>();
  });
});

describe("hint, error and truncate", () => {
  it("lets a text field, a text area and a select carry a hint and an error", () => {
    for (const tag of ["ui-text-field", "ui-text-area", "ui-select"] as const) {
      expect(COMPONENTS[tag].props).toContain("hint");
      expect(COMPONENTS[tag].props).toContain("error");
    }
    expectTypeOf<ComponentProps["ui-text-field"]["hint"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<ComponentProps["ui-select"]["error"]>().toEqualTypeOf<string | undefined>();
  });

  it("lets a text truncate", () => {
    expect(COMPONENTS["ui-text"].props).toContain("truncate");
    expectTypeOf<ComponentProps["ui-text"]["truncate"]>().toEqualTypeOf<boolean | undefined>();
  });
});

describe("the icon catalogue", () => {
  it("has no name twice, each a lowercase Lucide name", () => {
    expect(new Set(ICON_CATALOGUE).size).toBe(ICON_CATALOGUE.length);
    for (const name of ICON_CATALOGUE) expect(name).toMatch(/^[a-z0-9]+(-[a-z0-9]+)*$/);
  });

  it("offers the common icons first, then the whole Lucide library", () => {
    expect(ICON_CATALOGUE.slice(0, COMMON_ICONS.length)).toEqual([...COMMON_ICONS]);
    expect(new Set(ICON_CATALOGUE)).toEqual(new Set([...COMMON_ICONS, ...LUCIDE_ICON_NAMES]));
    expect(ICON_CATALOGUE.length).toBeGreaterThan(1000);
    // Each common icon is a current name, so it is not offered twice under two names.
    for (const name of COMMON_ICONS) expect(LUCIDE_ICON_NAMES, name).toContain(name);
  });

  it("tells a name of the catalogue from anything else", () => {
    expect(isCatalogueIcon("bot")).toBe(true);
    expect(isCatalogueIcon("zodiac-virgo")).toBe(true);
    expect(isCatalogueIcon("toString")).toBe(false);
    expect(isCatalogueIcon("no-such-icon")).toBe(false);
    expect(isCatalogueIcon(3)).toBe(false);
  });
});
