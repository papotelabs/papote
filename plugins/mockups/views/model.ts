// The Mockups views' logic, apart from drawing: what the tab's address names, the folder tree the
// mockups are filed in, and the links into the tab. A mockup's id is its folder and name joined by
// `/` (`auth/Sign in`); its address is those segments, so a folder's address is set apart by
// `~folder` (a name never starts with `~`: the backend refuses it).

import { folderOf, folderPath, folderTree, workspaceLink, type CatalogueIcon, type FolderNode } from "@papote/plugin/view";
import { mockupLink, type Kind } from "../shared/format.ts";
import type { MockupSummary } from "../shared/types.ts";

/** The tab's id, the first segment of its routes. */
export const TAB = "mockups";

export type MockupsRoute = { kind: "listing"; folder: string } | { kind: "mockup"; id: string };

export function routeOf(path: readonly string[]): MockupsRoute {
  const parts = path.filter((s) => s !== "");
  if (parts.length === 0) return { kind: "listing", folder: "" };
  const folder = folderOf(parts);
  if (folder !== null) return { kind: "listing", folder };
  return { kind: "mockup", id: parts.join("/") };
}

export function mockupPath(id: string): string[] {
  return id.split("/");
}

export function folderHref(folder: string): string {
  return workspaceLink([TAB, ...folderPath(folder)]);
}

export function mockupHref(id: string): string {
  return workspaceLink([TAB, ...mockupPath(id)]);
}

/** The menu of a mockup, drawn by the shell: the place `offer.mockup` of plugin.json gives. */
export const MOCKUP_MENU = "mockups.mockup";

/**
 * What the menu of a mockup (`offer.mockup` in plugin.json) is given: its fields for the prepared
 * prompts, `link` its `mockup:` link already encoded, so a prompt can ask for a link that works.
 */
export function menuContextOf(m: MockupSummary): Record<string, string> {
  return { id: m.id, name: m.name, dir: m.dir, path: m.path, kind: m.kind, link: mockupLink(m.id) };
}

/** The mockup `id` names, matched as the backend does: ignoring case. */
export function findMockup(mockups: readonly MockupSummary[], id: string): MockupSummary | undefined {
  return mockups.find((m) => m.id === id) ?? mockups.find((m) => m.id.toLowerCase() === id.toLowerCase());
}

/** A folder of the listing: the mockups filed directly in it (`items`), and its subfolders. */
export type Folder = FolderNode<MockupSummary>;

/** The folders the mockups are filed in, as a tree, folders and mockups by name in `locale`. */
export function mockupTree(mockups: readonly MockupSummary[], locale = "en"): Folder {
  return folderTree(mockups, (m) => m.dir, { locale, sortItems: (a, b, compare) => compare(a.name, b.name) });
}

/** Each kind's icon: a name of the shared icon catalogue, which the shell draws (`ICON_CATALOGUE`). */
export const KIND_ICONS: Readonly<Record<Kind, CatalogueIcon>> = { ui: "layout-dashboard", wireframe: "kanban", html: "file-code" };

/** The longest name the backend takes (`names::MAX_NAME`), in characters. */
export const MAX_NAME = 100;

/** `dir` as the backend files it (`names::check_dir`): `\` read as `/`, each part trimmed, empty parts left out. */
export function normalDir(dir: string): string {
  return dir.split(/[/\\]/).map((part) => part.trim()).filter((part) => part !== "").join("/");
}

/** The mockup of `mockups` named `name` in the folder `dir`, ignoring case, but `except` (the one renamed). */
export function takenIn(mockups: readonly MockupSummary[], dir: string, name: string, except?: string): MockupSummary | undefined {
  const folder = normalDir(dir);
  const id = (folder === "" ? name.trim() : `${folder}/${name.trim()}`).toLowerCase();
  return mockups.find((m) => m.id !== except && m.id.toLowerCase() === id);
}

/** A name as a title or a toast shows it: cut after 40 characters. */
export function shortName(name: string): string {
  const chars = [...name];
  return chars.length > 40 ? `${chars.slice(0, 40).join("")}…` : name;
}

/** Whether `name` matches the pane's filter: every word of it, ignoring case. */
export function matches(mockup: MockupSummary, query: string): boolean {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const text = mockup.id.toLowerCase();
  return words.every((w) => text.includes(w));
}
