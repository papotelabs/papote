// The providers' dots (state/pame.ts, ui/dock/look.ts): every provider known by name has its own
// fill, drawn apart from the surface it sits on (3:1, as WCAG asks of a graphic) in the light
// palette (base.css) and the dark one (theme.css), one fill for both.

import { describe, expect, it } from "vitest";
import base from "../src/styles/base.css?raw";
import theme from "../src/styles/theme.css?raw";
import { contrast, parseColor, type Rgb } from "../src/log/contrast";
import { KNOWN_PROVIDERS, providerDot, providerName } from "../src/state/pame";
import { provDot } from "../src/ui/dock/look";

/** The first `--name` of `css`, as a colour. */
function token(css: string, name: string): Rgb {
  const start = css.indexOf(`--${name}:`);
  const end = start < 0 ? -1 : css.indexOf(";", start);
  const value = end < 0 ? undefined : css.slice(start + name.length + 3, end).trim();
  const rgb = value === undefined ? null : parseColor(value);
  if (!rgb) throw new Error(`--${name} is not a colour: ${value ?? "absent"}`);
  return rgb;
}

/** The dot's fill, from its `bg-[#rrggbb]` class. */
function fill(id: string): Rgb {
  const hex = /bg-\[(#[0-9a-f]{6})\]/i.exec(provDot(providerDot(id)))?.[1];
  const rgb = hex === undefined ? null : parseColor(hex);
  if (!rgb) throw new Error(`${id}'s dot has no fill of its own`);
  return rgb;
}

const GROUNDS = [
  ["light", token(base, "surface")],
  ["dark", token(theme.slice(theme.indexOf(':root[data-theme="dark"]')), "surface")],
] as const;

describe("provider dots", () => {
  it("names Mistral and Mammouth and gives each its own dot", () => {
    expect(providerName("mistral")).toBe("Mistral");
    expect(providerName("mammouth")).toBe("Mammouth");
    expect(providerDot("mistral")).toBe("p-mistral");
    expect(providerDot("mammouth")).toBe("p-mammouth");
  });

  it("gives every known provider a fill no other has", () => {
    const fills = KNOWN_PROVIDERS.map((id) => fill(id).join(","));
    expect(new Set(fills).size).toBe(KNOWN_PROVIDERS.length);
  });

  describe.each(GROUNDS)("the %s palette", (_name, ground) => {
    it.each(KNOWN_PROVIDERS)("draws %s's dot apart from the surface", (id) => {
      expect(contrast(fill(id), ground)).toBeGreaterThanOrEqual(3);
    });
  });
});
