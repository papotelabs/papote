import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { createWandHost, namedHost } from "../src/ui/plugins/wandSlots";

const none = () => undefined;

describe("wand slots", () => {
  it("finds the nearest host that names a menu place, skipping unnamed ones", () => {
    createRoot((dispose) => {
      const card = createWandHost(undefined, { menu: () => "page", menuContext: none });
      const body = createWandHost(card, { menu: none, menuContext: none });
      const tools = createWandHost(body, { menu: () => "", menuContext: none });
      expect(namedHost(tools)).toBe(card);
      expect(namedHost(undefined)).toBeUndefined();
      expect(namedHost(createWandHost(undefined, { menu: () => null, menuContext: none }))).toBeUndefined();
      dispose();
    });
  });

  it("follows a menu that appears or goes", () => {
    createRoot((dispose) => {
      const [menu, setMenu] = createSignal<string | undefined>(undefined);
      const outer = createWandHost(undefined, { menu: () => "outer", menuContext: none });
      const inner = createWandHost(outer, { menu, menuContext: none });
      expect(namedHost(inner)).toBe(outer);
      setMenu("inner");
      expect(namedHost(inner)).toBe(inner);
      dispose();
    });
  });

  it("is claimed while any slot holds it, and a release counts once", () => {
    createRoot((dispose) => {
      const host = createWandHost(undefined, { menu: () => "page", menuContext: none, inRow: () => true });
      expect(host.inRow()).toBe(true);
      expect(host.claimed()).toBe(false);
      const a = host.claim();
      const b = host.claim();
      a();
      a();
      expect(host.claimed()).toBe(true);
      b();
      expect(host.claimed()).toBe(false);
      dispose();
    });
  });
});
