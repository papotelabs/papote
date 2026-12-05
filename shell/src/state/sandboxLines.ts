// The sandbox's lines on what a plugin asks for (wiki: Plugin sandbox › What the add card says):
// "Runs in the Papote sandbox" for a `wasm` backend, "Can run commands as you" beside each
// program, and the large-permission warning beside a program of the large list. Pure, so the
// rules are tested without a page.
//
// `programFlags` and `backend` are computed by the core (`PlannedPlugin`, `AddPluginData`); a card
// written before them has them absent or empty, so they are read defensively and the lines are
// then left out.

import type { BackendKind } from "@bindings/BackendKind";
import type { LargePermission } from "@bindings/LargePermission";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { ProgramFlag } from "@bindings/ProgramFlag";
import type { ToolHome } from "@bindings/ToolHome";
import { isRecord } from "../api/patch";

/** The line a `wasm` backend gets. */
export const SANDBOX_LINE = "Runs in the Papote sandbox. It can only reach what is listed.";

/**
 * The warning a `native` backend gets (only a power plugin has one, `"power": true`): it runs as
 * the person with no sandbox, so the permissions listed beside it are what it says, not a wall.
 */
export const NO_SANDBOX_LINE =
  "Power plugin: runs on your computer as you, with no Papote sandbox. It can read, change and send anything you can; the permissions listed are not enforced.";

/** The label beside every program. */
export const RUNS_AS_YOU = "Can run commands as you";

/** The stronger label beside a program of the large list, as the wiki's table words it. */
export const LARGE_WORDS: Record<LargePermission, string> = {
  "machine-control": "full control of the machine",
  "any-code": "can run any code",
  "remote-access": "remote access",
  elevation: "elevation",
};

/** Whether `value` is a class of the large list. */
export function isLarge(value: unknown): value is LargePermission {
  return typeof value === "string" && Object.hasOwn(LARGE_WORDS, value);
}

/** The `programFlags` of a plan or card; none when absent or unreadable, a bad entry left out. */
export function programFlagsOf(value: unknown): ProgramFlag[] {
  if (!Array.isArray(value)) return [];
  const out: ProgramFlag[] = [];
  for (const item of value as unknown[]) {
    if (!isRecord(item) || typeof item.name !== "string" || item.name === "") continue;
    out.push({ name: item.name, large: isLarge(item.large) ? item.large : null });
  }
  return out;
}

/** The `backend` of a plan or card; null when absent, unknown or none. */
export function backendOf(value: unknown): BackendKind | null {
  return value === "wasm" || value === "native" ? value : null;
}

/** A `programs` entry's name without its version: `git>=2.40` → `git` (the core's `parse_program`). */
export function programNameOf(entry: string): string {
  const cut = entry.search(/[<>=]/);
  return cut === -1 ? entry : entry.slice(0, cut);
}

/**
 * The large label of a tool folder a program is given (`permissions.programs.homes`): the program
 * runs with the person's own folder, so it reads and changes what is there.
 */
export const HOME_WORDS: Record<ToolHome, string> = {
  RUSTUP_HOME: "reads and changes your Rust toolchains (RUSTUP_HOME, ~/.rustup)",
  CARGO_HOME: "reads and changes your Cargo folder: registry, config and installed tools (CARGO_HOME, ~/.cargo)",
};

/** Whether `value` is a tool folder the core knows. */
export function isToolHome(value: unknown): value is ToolHome {
  return typeof value === "string" && Object.hasOwn(HOME_WORDS, value);
}

/** The tool folders the `programs` entry `entry` is given; none when absent, unreadable or unknown. */
export function homesFor(permissions: PluginPermissions, entry: string): ToolHome[] {
  const homes: unknown = permissions.programs.homes;
  if (!isRecord(homes)) return [];
  const list = homes[programNameOf(entry)];
  return Array.isArray(list) ? list.filter(isToolHome) : [];
}

/** The flag for the `programs` entry `entry`, or null when the core gave none (an older card). */
export function flagFor(flags: readonly ProgramFlag[], entry: string): ProgramFlag | null {
  const name = programNameOf(entry);
  return flags.find((f) => f.name === name) ?? null;
}
