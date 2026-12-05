// The Mockups views' logic, apart from drawing: what the tab's address names, the folder tree the
// mockups are filed in, and the links into the tab. A mockup's id is its folder and name joined by
// `/` (`auth/Sign in`); its address is those segments, so a folder's address is set apart by
// `~folder` (a name never starts with `~`: the backend refuses it).

import { workspaceLink } from "@papote/plugin/view";
import type { Kind } from "../shared/format.ts";
import type { MockupSummary } from "../shared/types.ts";

/** The tab's id, the first segment of its routes. */
export const TAB = "mockups";

export type MockupsRoute = { kind: "listing"; folder: string } | { kind: "mockup"; id: string };

export const FOLDER_PART = "~folder";

export function routeOf(path: readonly string[]): MockupsRoute {
  const parts = path.filter((s) => s !== "");
  const [first, ...rest] = parts;
  if (first === undefined) return { kind: "listing", folder: "" };
  if (first === FOLDER_PART) return { kind: "listing", folder: rest.join("/") };
  return { kind: "mockup", id: parts.join("/") };
}

export function folderPath(folder: string): string[] {
  return folder === "" ? [] : [FOLDER_PART, ...folder.split("/")];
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

/** The mockup `id` names, matched as the backend does: ignoring case. */
export function findMockup(mockups: readonly MockupSummary[], id: string): MockupSummary | undefined {
  return mockups.find((m) => m.id === id) ?? mockups.find((m) => m.id.toLowerCase() === id.toLowerCase());
}

export interface Folder {
  name: string;
  path: string;
  mockups: MockupSummary[];
  folders: Folder[];
}

/** The folders the mockups are filed in, as a tree, folders and mockups by name in `locale`. */
export function folderTree(mockups: readonly MockupSummary[], locale = "en"): Folder {
  const root: Folder = { name: "", path: "", mockups: [], folders: [] };
  for (const mockup of mockups) {
    let folder = root;
    for (const name of mockup.dir === "" ? [] : mockup.dir.split("/")) {
      let child = folder.folders.find((each) => each.name === name);
      if (child === undefined) {
        child = { name, path: folder.path === "" ? name : `${folder.path}/${name}`, mockups: [], folders: [] };
        folder.folders.push(child);
      }
      folder = child;
    }
    folder.mockups.push(mockup);
  }
  const collator = new Intl.Collator(locale, { sensitivity: "base", numeric: true });
  const sort = (folder: Folder): void => {
    folder.folders.sort((a, b) => collator.compare(a.name, b.name));
    folder.mockups.sort((a, b) => collator.compare(a.name, b.name));
    folder.folders.forEach(sort);
  };
  sort(root);
  return root;
}

export function findFolder(root: Folder, path: string): Folder | undefined {
  if (path === "") return root;
  let folder: Folder | undefined = root;
  for (const name of path.split("/")) {
    folder = folder?.folders.find((f) => f.name === name);
    if (folder === undefined) return undefined;
  }
  return folder;
}

export function countMockups(folder: Folder): number {
  return folder.mockups.length + folder.folders.reduce((n, f) => n + countMockups(f), 0);
}

/** Every folder of the tree, `/`-separated, the top level first as "". */
export function allFolders(root: Folder): string[] {
  const out: string[] = [];
  const walk = (folder: Folder) => {
    out.push(folder.path);
    folder.folders.forEach(walk);
  };
  walk(root);
  return out;
}

/** The breadcrumb's parts down to `folder`: each name and its path. */
export function crumbs(folder: string): { name: string; path: string }[] {
  if (folder === "") return [];
  const names = folder.split("/");
  return names.map((name, i) => ({ name, path: names.slice(0, i + 1).join("/") }));
}

/** Icons the shell draws (shell/src/ui/lib/Icon.tsx). */
export const KIND_ICONS: Readonly<Record<Kind, string>> = { ui: "layout-dashboard", wireframe: "kanban", html: "file-code" };

/** Whether `name` matches the pane's filter: every word of it, ignoring case. */
export function matches(mockup: MockupSummary, query: string): boolean {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const text = mockup.id.toLowerCase();
  return words.every((w) => text.includes(w));
}
