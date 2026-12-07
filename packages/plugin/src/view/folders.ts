// The folder model of a plugin that files its items (pages, mockups) in folders named by a `dir`
// path (`a/b`): the address of a folder in the tab, the tree of folders, a folder found by path, the
// breadcrumb's parts, and the rows a `ui-tree` draws from the tree. Pure: no worker, no calls.

import type { TreeItem } from "./treeModel.js";

/** The first segment of a folder's address in a tab. Only an item named exactly `~folder` is shadowed. */
export const FOLDER_PART = "~folder";

/** The tab's path for the listing of `folder` (`a/b`), the top level when empty. */
export function folderPath(folder: string): string[] {
  return folder === "" ? [] : [FOLDER_PART, ...folder.split("/")];
}

/** The folder a tab path names (`~folder/a/b` gives `a/b`, empty segments dropped), or null when it is not a folder's address. */
export function folderOf(path: readonly string[]): string | null {
  const [first, ...rest] = path;
  return first === FOLDER_PART ? rest.filter((s) => s !== "").join("/") : null;
}

/** A folder: the items filed directly in it, and its subfolders. */
export interface FolderNode<T> {
  name: string;
  /** `/`-separated, empty for the root. */
  path: string;
  items: T[];
  folders: FolderNode<T>[];
}

export interface FolderTreeOptions<T> {
  /** The collation of folder names (and of items when `sortItems`). Default `en`. */
  locale?: string;
  /** Orders the items of each folder; absent, they keep the order given. */
  sortItems?: (a: T, b: T, compare: (a: string, b: string) => number) => number;
}

/**
 * The folders `items` are filed in (`dirOf(item)`: `a/b`, empty for the top), as a tree. A folder
 * exists while an item is in it or in one of its subfolders. Folders go by name, numbers by value.
 */
export function folderTree<T>(items: readonly T[], dirOf: (item: T) => string, options: FolderTreeOptions<T> = {}): FolderNode<T> {
  const root: FolderNode<T> = { name: "", path: "", items: [], folders: [] };
  const byPath = new Map<string, FolderNode<T>>([["", root]]);
  for (const item of items) {
    const dir = dirOf(item);
    let folder = byPath.get(dir);
    if (folder === undefined) {
      folder = root;
      for (const name of dir.split("/")) {
        const path: string = folder.path === "" ? name : `${folder.path}/${name}`;
        let child = byPath.get(path);
        if (child === undefined) {
          child = { name, path, items: [], folders: [] };
          byPath.set(path, child);
          folder.folders.push(child);
        }
        folder = child;
      }
    }
    folder.items.push(item);
  }
  const collator = new Intl.Collator(options.locale ?? "en", { sensitivity: "base", numeric: true });
  const compare = (a: string, b: string) => collator.compare(a, b);
  const sortItems = options.sortItems;
  const sort = (folder: FolderNode<T>): void => {
    folder.folders.sort((a, b) => compare(a.name, b.name));
    if (sortItems) folder.items.sort((a, b) => sortItems(a, b, compare));
    folder.folders.forEach(sort);
  };
  sort(root);
  return root;
}

/** The folder at `path` (`a/b`) under `root`, or undefined when no item is filed in or under it. */
export function findFolder<T>(root: FolderNode<T>, path: string): FolderNode<T> | undefined {
  let folder: FolderNode<T> | undefined = root;
  for (const name of path === "" ? [] : path.split("/")) {
    folder = folder.folders.find((each) => each.name === name);
    if (folder === undefined) return undefined;
  }
  return folder;
}

/** How many items a folder holds, its subfolders' included. */
export function countFolderItems<T>(folder: FolderNode<T>): number {
  return folder.items.length + folder.folders.reduce((sum, each) => sum + countFolderItems(each), 0);
}

/** Every folder in use below `root`, `a`, `a/b`…, in tree order (not the root itself). */
export function allFolders<T>(root: FolderNode<T>): string[] {
  return root.folders.flatMap((folder) => [folder.path, ...allFolders(folder)]);
}

/** The folders from the top down to `path`: `a/b` gives `[a, a/b]`, for a breadcrumb. */
export function crumbs(path: string): { name: string; path: string }[] {
  const names = path === "" ? [] : path.split("/");
  return names.map((name, i) => ({ name, path: names.slice(0, i + 1).join("/") }));
}

/** The key and value of a row of a folder tree. */
export interface FolderRow<V> {
  key: string;
  value: V;
}

/**
 * The nodes `TreeRows` flattens for a `ui-tree`: the subfolders (each opened to its own content,
 * listed only while open), then the items. `folderRow` and `itemRow` give each node's key and value.
 */
export function folderItems<T, V>(
  folder: FolderNode<T>,
  folderRow: (folder: FolderNode<T>) => FolderRow<V>,
  itemRow: (item: T) => FolderRow<V>,
): TreeItem<V>[] {
  return [
    ...folder.folders.map((sub): TreeItem<V> => ({ ...folderRow(sub), children: () => folderItems(sub, folderRow, itemRow) })),
    ...folder.items.map((item): TreeItem<V> => itemRow(item)),
  ];
}
