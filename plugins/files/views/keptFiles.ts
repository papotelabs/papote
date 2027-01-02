// One value per file of every root, in one kept map (`keptState().map`, views/kept.ts): the map's
// ids are `<root key>:<path>` (root.ts: a slug holds no `:`, the main checkout's key is empty), and
// this class reads and writes it from the root shown, so what is kept for one root never shows on
// another. Without a kept map (a unit test, a module used alone) it keeps the values in memory.

import type { KeptMap } from "@papote/plugin/view";
import { moved, within } from "./address.ts";

/** The longest `keep` name the shell takes (the SDK's `KEEP_NAME_MAX`). */
const KEEP_MAX = 200;

/**
 * A `keep` name for what is shown of `id` (a file of a root, `docId`): `prefix` and `id`, or
 * `prefix` and a fingerprint of `id` when that is too long or holds a control character.
 */
export function keepName(prefix: string, id: string): string {
  const name = prefix + id;
  if (name.length <= KEEP_MAX && !/\p{Cc}/u.test(name)) return name;
  let hash = 0x811c9dc5;
  for (let i = 0; i < id.length; i++) hash = Math.imul(hash ^ id.charCodeAt(i), 0x01000193);
  return `${prefix}#${id.length}:${(hash >>> 0).toString(36)}`;
}

/** A `KeptMap` held in memory only, for a class made without the view's kept state. */
export function memoryMap<T>(): KeptMap<T> {
  const entries = new Map<string, T>();
  const map: KeptMap<T> = {
    key: "memory",
    get: (id) => entries.get(id),
    set(id, value) {
      entries.delete(id);
      entries.set(id, value);
    },
    delete(id) {
      entries.delete(id);
    },
    ids: () => [...entries.keys()],
    prune(keep) {
      for (const id of [...entries.keys()]) if (!keep(id)) entries.delete(id);
    },
  };
  return map;
}

/** The files' values of every root, read and written from the root shown. */
export class FileMap<T> {
  private root = "";
  private readonly map: KeptMap<T>;

  constructor(map: KeptMap<T> = memoryMap<T>()) {
    this.map = map;
  }

  private static id(root: string, path: string): string {
    return `${root}:${path}`;
  }

  /** The paths kept for the root `root`, least recently set first. */
  private pathsOf(root: string): string[] {
    const prefix = FileMap.id(root, "");
    return this.map.ids().filter((id) => id.startsWith(prefix)).map((id) => id.slice(prefix.length));
  }

  /** The tab shows the root `to` (its key, root.ts). */
  showRoot(to: string): void {
    this.root = to;
  }

  get(path: string): T | undefined {
    return this.map.get(FileMap.id(this.root, path));
  }

  set(path: string, value: T): void {
    this.map.set(FileMap.id(this.root, path), value);
  }

  delete(path: string): void {
    this.map.delete(FileMap.id(this.root, path));
  }

  /** The root `key` is gone: what was kept of its files goes. */
  forgetRoot(key: string): void {
    const prefix = FileMap.id(key, "");
    this.map.prune((id) => !id.startsWith(prefix));
  }

  /** A file or folder of the root `key` (the one shown by default) was renamed or moved: its files keep their values. */
  renamed(from: string, to: string, key = this.root): void {
    for (const path of this.pathsOf(key)) {
      if (!within(path, from)) continue;
      const value = this.map.get(FileMap.id(key, path));
      this.map.delete(FileMap.id(key, path));
      if (value !== undefined) this.map.set(FileMap.id(key, moved(path, from, to)), value);
    }
  }
}
