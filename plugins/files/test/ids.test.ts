// The ids the view holds (shared/ids.ts) against plugin.json and the SDK: an editor slot the
// manifest offers but the view never asks draws nothing (review P1: `files.editor.changes`).

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { EDITOR_PUSHED_SLOTS } from "@papote/plugin";
import { COMMANDS, EDITOR_SLOTS, MENU_ITEMS } from "../shared/ids.ts";
import { EDITOR_EXTENSIONS } from "../views/editorExtensions.ts";
import { isAction } from "../shared/types.ts";

interface Manifest {
  offer: Record<string, { kind: string }>;
  contribute: Record<string, { id: string; handler?: string }[]>;
}

const manifest = JSON.parse(readFileSync(new URL("../plugin.json", import.meta.url), "utf8")) as Manifest;

const ids = (slot: string, handler: string): string[] =>
  (manifest.contribute[slot] ?? []).filter((c) => c.handler === handler).map((c) => c.id);

describe("the ids the view shares with plugin.json", () => {
  it("asks every editor slot the manifest offers", () => {
    const offered = Object.entries(manifest.offer)
      .filter(([name, o]) => name.startsWith("editor.") && o.kind !== "menu")
      .map(([name]) => `files.${name}`);
    expect([...EDITOR_SLOTS].sort()).toEqual(offered.sort());
    expect(EDITOR_EXTENSIONS).toEqual([...EDITOR_SLOTS]);
  });

  it("asks every slot the editor widget pushes live", () => {
    // The widget names a slot in camelCase (`inlayHints`), the manifest in kebab-case (`inlay-hints`).
    for (const name of EDITOR_PUSHED_SLOTS) expect(EDITOR_EXTENSIONS).toContain(`files.editor.${name.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`);
  });

  it("lists the menu items and commands the manifest routes to the view", () => {
    expect([...MENU_ITEMS]).toEqual(ids("shell.menu", "menu.run"));
    expect([...COMMANDS]).toEqual(ids("shell.command", "command.run"));
  });

  it("takes an action of each of them, and no other", () => {
    for (const action of [...MENU_ITEMS, ...COMMANDS]) expect(isAction({ action })).toBe(true);
    expect(isAction({ action: "explain-file" })).toBe(false);
  });
});
