// The open tabs kept across reloads (openFiles.ts): the paths of each root's tabs, in order, and
// its current file, in the view's own store (`viewState`: Papote keeps it per plugin and
// workspace). One value holds every root, the one written last first. Never a file's text nor its
// unsaved edits: those are the editor's. Read leniently, as anything a store gives back; a text a
// reply was sent (sent.ts) is no file and is left out.

import { viewState } from "@papote/plugin/view";
import { isFolderInfo } from "../shared/types.ts";
import { callAt } from "./root.ts";
import { isSent } from "./sent.ts";
import type { TabsKept } from "./tabList.ts";
import { reason } from "./util.ts";

/** The store's key of the tabs. */
export const TABS_KEY = "files.tabs";
/** Tabs kept per root, and roots kept, at most: the value stays well under the store's 16 KiB. */
export const MAX_TABS = 40;
export const MAX_ROOTS = 6;
/** The longest path kept: a longer one is left out rather than cut. */
const MAX_PATH = 400;
/** The value's size at most, in characters of JSON; over it the roots written longest ago go. */
const MAX_JSON = 12_000;

/** The tabs of each root, by root key (root.ts), the one written last first. */
export type KeptRoots = Map<string, TabsKept>;

const isPath = (v: unknown): v is string => typeof v === "string" && v !== "" && v.length <= MAX_PATH && !isSent(v);

/** What the store holds, read as the tabs of each root: anything else is no tab. */
export function readKept(value: unknown): KeptRoots {
  const out: KeptRoots = new Map();
  const roots = (value as { roots?: unknown } | null)?.roots;
  if (!Array.isArray(roots)) return out;
  for (const r of roots.slice(0, MAX_ROOTS) as { root?: unknown; paths?: unknown; current?: unknown }[]) {
    if (typeof r !== "object" || r === null || typeof r.root !== "string" || !Array.isArray(r.paths) || out.has(r.root)) continue;
    const paths = [...new Set(r.paths.filter(isPath))].slice(0, MAX_TABS);
    if (paths.length > 0) out.set(r.root, { paths, current: isPath(r.current) && paths.includes(r.current) ? r.current : null });
  }
  return out;
}

/** `kept` as the store's value: at most {@link MAX_ROOTS} roots of {@link MAX_TABS} tabs, within {@link MAX_JSON}. */
export function keptValue(kept: KeptRoots): { roots: { root: string; paths: string[]; current: string | null }[] } {
  const roots = [...kept].slice(0, MAX_ROOTS).map(([root, tabs]) => {
    const paths = tabs.paths.filter(isPath).slice(0, MAX_TABS);
    return { root, paths, current: tabs.current !== null && paths.includes(tabs.current) ? tabs.current : null };
  });
  while (roots.length > 1 && JSON.stringify({ roots }).length > MAX_JSON) roots.pop();
  return { roots: roots.filter((r) => r.paths.length > 0) };
}

/** `kept` with the root `key` now holding `tabs`, first; a root with no tab is dropped. */
export function withRoot(kept: KeptRoots, key: string, tabs: TabsKept): KeptRoots {
  const rest = [...kept].filter(([k]) => k !== key);
  return new Map(tabs.paths.length > 0 ? [[key, tabs], ...rest] : rest);
}

/**
 * Whether the file `path` of the root `at` (a slug, null for the main checkout) is gone: the
 * backend finds none, or a folder took its place. A call that fails for another reason says
 * nothing of the file: its tab stays.
 */
export async function isGoneFile(at: string | null, path: string): Promise<boolean> {
  try {
    return isFolderInfo(await callAt<unknown>(at, "file.info", { path }));
  } catch (error) {
    return reason(error).includes("file not found");
  }
}

/** The tabs kept, or null when they could not be read (which is not "no tabs": nothing may be written over them). */
export async function loadKept(): Promise<KeptRoots | null> {
  try {
    return readKept(await viewState.get(TABS_KEY));
  } catch (e) {
    console.warn("files: the open tabs were not read", e);
    return null;
  }
}

/** Writes `kept`; a failure is logged, and the next change writes again. */
export async function storeKept(kept: KeptRoots): Promise<void> {
  try {
    await viewState.set(TABS_KEY, keptValue(kept));
  } catch (e) {
    console.warn("files: the open tabs were not kept", e);
  }
}
